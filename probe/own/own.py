"""The spike's mechanisms (spike/ondsel/spike.cpp) solved another way, to weigh OndselSolver
against: damped least squares on every joint's error at once, nothing dropped, no constraint
called redundant. own.py <the spike's results, to check the random cases are the same ones>

Every quantity carries its derivative by each free part's move (three lengths) and turn (three
angles about the world's axes), by the product rule. A step solves (J J' + damping) by SVD, so
a constraint repeated any number of times is no trouble."""

import collections
import math
import re
import sys
import time

import numpy as np

ANGLE_MM = 100.0  # an angle's error is weighed as the length it makes over 100 mm


class Val:
    """A 3-vector or a number, with its derivative."""

    def __init__(self, v, j):
        self.v, self.j = v, j

    def __sub__(self, o):
        return Val(self.v - o.v, self.j - o.j)

    def dot(self, o):
        return Val(np.array([self.v @ o.v]), (self.j.T @ o.v + o.j.T @ self.v)[None, :])

    def times(self, s):  # by a Val number
        return Val(self.v * s.v[0], self.j * s.v[0] + np.outer(self.v, s.j[0]))

    def norm(self):
        n = math.sqrt(self.v @ self.v)
        u = self.v / n if n > 1e-12 else np.array([1.0, 0, 0])
        return Val(np.array([n]), (u @ self.j)[None, :])

    def less(self, c):
        return Val(self.v - c, self.j)

    def by(self, c):
        return Val(self.v * c, self.j * c)


def skew(a):
    return np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])


def turn(w):
    a = math.sqrt(w @ w)
    k = skew(w)
    if a < 1e-9:
        return np.eye(3) + k
    return np.eye(3) + math.sin(a) / a * k + (1 - math.cos(a)) / (a * a) * (k @ k)


def orthonormal(r):
    x = r[:, 0] / np.linalg.norm(r[:, 0])
    z = np.cross(x, r[:, 1])
    z /= np.linalg.norm(z)
    return np.column_stack([x, np.cross(z, x), z])


class Asm:
    def __init__(self):
        self.pose, self.fixed, self.joints = {}, set(), []

    def ground(self, name, p=(0, 0, 0), r=None):
        self.part(name, p, r)
        self.fixed.add(name)

    def part(self, name, p=(0, 0, 0), r=None):
        self.pose[name] = (np.array(p, float), np.eye(3) if r is None else r)

    def joint(self, name, kind, a, ma, b, mb, d=0.0):
        self.joints.append((name, kind, a, frame(ma), b, frame(mb), d))

    def rows(self, joint, pose, at, n):
        name, kind, a, (ap, ar), b, (bp, br), d = joint

        def side(part, mp, mr):
            p, r = pose[part]
            arm, axes = r @ mp, r @ mr
            jp, js = np.zeros((3, n)), [np.zeros((3, n)) for _ in range(3)]
            if part in at:
                k = at[part]
                jp[:, k:k + 3] = np.eye(3)
                jp[:, k + 3:k + 6] = -skew(arm)
                for i in range(3):
                    js[i][:, k + 3:k + 6] = -skew(axes[:, i])
            return Val(p + arm, jp), [Val(axes[:, i], js[i]) for i in range(3)]

        i, ia = side(a, ap, ar)
        k, ka = side(b, bp, br)
        off, zi, zk = i - k, ia[2], ka[2]
        same = (zi - zk).by(ANGLE_MM)
        across = off - zk.times(off.dot(zk))
        if kind == "fixed":
            return [off] + [(ia[c] - ka[c]).by(ANGLE_MM) for c in range(3)]
        if kind == "revolute":
            return [off, same]
        if kind == "cylindrical":
            return [across, same]
        if kind == "slider":
            return [across] + [(ia[c] - ka[c]).by(ANGLE_MM) for c in range(3)]
        if kind == "ball":
            return [off]
        if kind == "parallel":
            return [same]
        if kind == "perpendicular":
            return [zi.dot(zk).by(ANGLE_MM)]
        if kind == "angle":
            return [zi.dot(zk).less(math.cos(d)).by(ANGLE_MM)]
        if kind == "planar":
            return [off.dot(zi).less(-d), same]
        if kind == "sph-sph":
            return [off.norm().less(d)]
        raise ValueError(kind)

    def system(self, pose, at, n):
        rows = [v for j in self.joints for v in self.rows(j, pose, at, n)]
        return np.concatenate([v.v for v in rows]), np.vstack([v.j for v in rows])

    def solve(self, limit=300):
        """Its steps, and "holds" or "doesn't": the error's least value reached, if not zero."""
        free = [p for p in sorted(self.pose) if p not in self.fixed]
        at = {p: 6 * i for i, p in enumerate(free)}
        n = 6 * len(free)
        scale = np.tile([1.0] * 3 + [1 / ANGLE_MM] * 3, len(free))
        pose, damping = dict(self.pose), 1e-3
        e, j = self.system(pose, at, n)
        steps, nudged = 0, False
        while steps < limit and np.abs(e).max() > 1e-11:
            steps += 1
            u, s, vt = np.linalg.svd(j * scale, full_matrices=False)
            dx = -scale * (vt.T @ (s / (s * s + damping * damping) * (u.T @ e)))
            new = dict(pose)
            for p, k in at.items():
                new[p] = (pose[p][0] + dx[k:k + 3], orthonormal(turn(dx[k + 3:k + 6]) @ pose[p][1]))
            e2, j2 = self.system(new, at, n)
            if e2 @ e2 < e @ e:
                small = np.abs(dx / scale).max() < 1e-13 * (1 + 0)
                pose, e, j = new, e2, j2
                damping = max(damping / 10, 1e-9)
                if small:
                    break
            else:
                damping = max(damping * 10, 1e-6)
                if damping > 1e6 or np.abs(dx / scale).max() < 1e-13:
                    # Stuck where the errors' gradient is nothing but the errors aren't: a
                    # joint turned right over, or links in line. Once, move off it by a set turn.
                    if nudged or np.abs(e).max() < 1e-9:
                        break
                    nudged, damping = True, 1e-3
                    for q, p in enumerate(at):
                        w = np.array([0.0123, 0.0217, 0.0318]) * (1 + q) / len(at)
                        pose[p] = (pose[p][0] + np.array([0.1, 0.2, 0.3]), turn(w) @ pose[p][1])
                    e, j = self.system(pose, at, n)
        self.pose = pose
        s = np.linalg.svd(j * scale, compute_uv=False)
        rank = int((s > 1e-7 * max(s.max(initial=0), 1)).sum())
        worst = np.abs(e).max()
        return ("holds" if worst < 1e-6 else "doesn't"), steps, n - rank, len(e), worst

    def errors(self):
        out = {}
        for j in self.joints:
            rows = self.rows(j, self.pose, {}, 0)
            out[j[0]] = max(np.abs(r.v).max() for r in rows)
        return out


def frame(f):
    p, r = f
    return np.array(p, float), np.eye(3) if r is None else r


def rot(axis, deg):
    w = np.zeros(3)
    w[axis] = math.radians(deg)
    return turn(w)


O = ((0, 0, 0), None)


def cases():
    def hinge():
        m = Asm(); m.ground("g"); m.part("arm", (3, -2, 5), rot(2, 30) @ rot(0, 10))
        m.joint("pin", "revolute", "g", O, "arm", O)
        return m

    def door(second):
        m = Asm(); m.ground("frame"); m.part("door", (2, 1, -3), rot(2, 25) @ rot(1, 4))
        m.joint("lower", "revolute", "frame", O, "door", O)
        m.joint("upper", "revolute", "frame", ((0, 0, 100), None), "door", (second, None))
        return m

    def twice():
        m = Asm(); m.ground("g"); m.part("block", (4, 1, 0))
        m.joint("at0", "fixed", "g", O, "block", O)
        m.joint("at10", "fixed", "g", ((10, 0, 0), None), "block", O)
        return m

    def links(p, q, h):
        up = math.degrees(math.atan2(h, 50))
        m = Asm(); m.ground("g")
        m.part("first", (0, 0, 0), rot(2, up)); m.part("second", (50, h, 0), rot(2, -up))
        m.joint("A", "revolute", "g", O, "first", O)
        m.joint("B", "revolute", "first", ((p, 0, 0), None), "second", O)
        m.joint("C", "revolute", "second", ((q, 0, 0), None), "g", ((100, 0, 0), None))
        return m

    def fixed(deg):
        m = Asm(); m.ground("g"); m.part("block", (1, 2, 3), rot(2, deg))
        m.joint("fix", "fixed", "g", O, "block", O)
        return m

    def lean(kind, d=0.0):
        m = Asm(); m.ground("g"); m.part("block", (5, 0, 0))
        m.joint(kind, kind, "g", O, "block", O, d)
        return m

    def flat():
        m = Asm(); m.ground("g")
        m.part("crank"); m.part("coupler", (40, 0, 0)); m.part("rocker", (100, 0, 0))
        m.joint("A", "revolute", "g", O, "crank", O)
        m.joint("B", "revolute", "crank", ((40, 0, 0), None), "coupler", O)
        m.joint("C", "revolute", "coupler", ((100, 0, 0), None), "rocker", ((40, 0, 0), None))
        m.joint("D", "revolute", "rocker", O, "g", ((100, 0, 0), None))
        return m

    def fourbar(size):
        s = size
        m = Asm(); m.ground("g")
        m.part("crank", (0, 0, 0), rot(2, 60)); m.part("coupler", (20 * s, 34.64 * s, 0), rot(2, 26.6))
        m.part("rocker", (100 * s, 0, 0), rot(2, 83.26))
        m.joint("A", "revolute", "g", O, "crank", O)
        m.joint("B", "revolute", "crank", ((40 * s, 0, 0), None), "coupler", O)
        m.joint("C", "revolute", "coupler", ((100 * s, 0, 0), None), "rocker", ((80 * s, 0, 0), None))
        m.joint("D", "revolute", "rocker", O, "g", ((100 * s, 0, 0), None))
        return m

    def apart():
        m = Asm(); m.ground("g"); m.part("block")
        m.joint("apart", "sph-sph", "g", O, "block", O, 10)
        return m

    yield "hinge", hinge()
    yield "door", door((0, 0, 100))
    yield "door-half-mm-out", door((0.5, 0, 100))
    yield "door-10-mm-out", door((10, 0, 100))
    yield "door-short", door((0, 0, 90))
    yield "fixed-twice", twice()
    yield "links-too-short", links(30, 40, 20)
    yield "links-just-reach", links(60, 40, 20)
    yield "links-elbow-up", links(70, 70, 20)
    yield "links-elbow-down", links(70, 70, -20)
    yield "links-elbow-flat", links(70, 70, 0)
    for d in (60, 100, 170, 180):
        yield f"fixed-turned-{d}", fixed(d)
    yield "perpendicular-from-parallel", lean("perpendicular")
    yield "angle-from-parallel", lean("angle", math.pi / 6)
    yield "parallelogram-flat", flat()
    yield "distance-from-coincident", apart()
    for s in (0.001, 1, 1000):
        yield f"fourbar-size-{s}", fourbar(s)


class Rng:
    M = (1 << 64) - 1

    def __init__(self, s):
        self.s = s

    def next(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & self.M
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & self.M
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & self.M
        return z ^ (z >> 31)

    def unit(self):
        return (self.next() >> 11) * 2.0 ** -53

    def within(self, a, b):
        return a + (b - a) * self.unit()

    def below(self, n):
        return self.next() % n

    def v(self, r):
        return np.array([self.within(-r, r) for _ in range(3)])

    def m(self, spread=None):
        w = self.within(-1, 1) if spread is None else 1.0
        r = 1.0 if spread is None else spread
        q = np.array([w] + [self.within(-r, r) for _ in range(3)])
        n = np.linalg.norm(q)
        if n < 1e-3:
            return np.eye(3)
        w, x, y, z = q / n
        return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                         [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                         [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


KINDS = ["fixed", "revolute", "cylindrical", "slider", "ball", "parallel", "planar", "sph-sph"]


def random_case(seed):
    g = Rng((seed * 7919 + 1) & Rng.M)
    solvable = seed % 2 == 0
    n = 1 + g.below(5)
    extra = g.below(4)
    off, spread = (5, 0.05) if seed % 4 < 2 else (40, 0.6)
    m = Asm()
    truth = [(np.zeros(3), np.eye(3))]
    m.ground("p0")
    for i in range(1, n + 1):
        t = (g.v(100), g.m())
        truth.append(t)
        m.part(f"p{i}", t[0] + g.v(off), t[1] @ g.m(spread))
    for j in range(n + extra):
        b = j + 1 if j < n else 1 + g.below(n)
        a = g.below(j + 1) if j < n else g.below(n + 1)
        if a == b:
            a = 0
        kind = KINDS[g.below(8)]
        d = g.within(5, 50) if kind == "sph-sph" else 0.0
        wp, wr = g.v(100), g.m()

        def local(k, p):
            tp, tr = truth[k]
            return tr.T @ (p - tp), tr.T @ wr

        ma = local(a, wp)
        mb = local(b, wp + d * wr[:, 0] if kind == "sph-sph" else wp)
        if not solvable:
            ma = (g.v(30), g.m())
            mb = (g.v(30), g.m())
        m.joint(f"j{j}", kind, f"p{a}", ma, f"p{b}", mb, d)
    return m, n, n + extra


def main():
    for name, m in cases():
        said, steps, dof, rows, worst = m.solve()
        off = ", ".join(f"{k} {v:.6g}" for k, v in m.errors().items() if v > 1e-6)
        poses = "; ".join(f"{k} {' '.join(f'{x:.9g}' for x in p[0] + 0.0)}" for k, p in m.pose.items() if k not in m.fixed)
        print(f"{name}: {said} in {steps} steps, dof {dof}, worst {worst:.3g}; {poses}" + (f"; off {off}" if off else ""))
    ondsel = {}
    for line in open(sys.argv[1]):
        r = re.match(r"random (\d+) (\w+) parts (\d+) joints (\d+) (\S+): .*, worst (\S+) mm (\S+), dof", line)
        if r:
            ondsel[int(r[1])] = r
    counts, both, same, slow = collections.Counter(), collections.Counter(), 0, []
    unlike = []
    for seed in range(1000):
        m, parts, joints = random_case(seed)
        r = ondsel.get(seed)
        if r:
            assert (int(r[3]), int(r[4])) == (parts, joints), seed
        t = time.perf_counter()
        said, steps, dof, rows, worst = m.solve()
        slow.append((steps, seed, time.perf_counter() - t))
        family = ("solvable" if seed % 2 == 0 else "arbitrary") + (" near" if seed % 4 < 2 else " far")
        family += " with loops" if joints > parts else " no loops"
        theirs = "hung" if not r else {"HOLDS": "held", "RETURNED-WRONG": "wrong", "THREW": "threw"}[r[5].rstrip(":")]
        counts[(family, said)] += 1
        both[(family, theirs, said)] += 1
        if theirs == "held" and said != "holds":
            unlike.append(f"{seed} {family} worst {worst:.3g} after {steps}")
    for k, v in sorted(counts.items()):
        print("random", *k, v, sep=" | ")
    print("OndselSolver's answer | this one's")
    for k, v in sorted(both.items()):
        print("both", *k, v, sep=" | ")
    print("held by OndselSolver alone:", *unlike, sep="\n  ")
    slow.sort(reverse=True)
    print("most steps:", slow[:5], "median steps:", slow[500][0])


main()
