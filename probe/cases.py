# Temporary: the cases slant.cpp runs, each with its overlap integrated here, in closed form
# along the tube and across it, and by tanh-sinh over the pieces of the third direction. The
# same overlap in the tube's own cylindrical coordinates comes to within 1e-6 of it.
#   python3 -I cases.py random.jsonl > cases.tsv     (random.jsonl: 3,000 tubes and rods)
#   python3 -I cases.py again cases.tsv > again.tsv  (the rod drawn from other angles)
import json, math, random, sys

TS = []
for k in range(-256, 257):
    t = k / 64.0
    u = math.pi / 2 * math.sinh(t)
    if abs(u) < 340:
        TS.append((t > 0, 1 / (math.exp(abs(u)) * math.cosh(u)), math.pi / 2 * math.cosh(t) / math.cosh(u) ** 2 / 64))


def overlap(b, a, h, r, off, lean, at):
    """A tube, radii a < b, z 0 to h, and an endless rod of radius r through (0, off, at),
    leaning `lean` degrees from z towards x."""
    s, c = math.sin(math.radians(lean)), math.cos(math.radians(lean))
    if abs(c) < 1e-15:
        c = 0.0
    low, high = -at, h - at

    def length(x, w):
        return max(min((x * c + w) / s, high) - max((x * c - w) / s, low), 0.0)

    def between(p, q, w):
        if q <= p:
            return 0.0
        at_ = {p, q}
        if c > 0:
            for v in ((high * s - w) / c, (high * s + w) / c, (low * s - w) / c, (low * s + w) / c):
                if p < v < q:
                    at_.add(v)
        at_ = sorted(at_)
        return sum((n - m) * length((m + n) / 2, w) for m, n in zip(at_, at_[1:]))

    def area(y):
        w2 = (r - (y - off)) * (r + (y - off))
        if w2 <= 0:
            return 0.0
        w = math.sqrt(w2)
        outer = math.sqrt(max((b - y) * (b + y), 0))
        inner = math.sqrt((a - y) * (a + y)) if abs(y) < a else 0.0
        if inner > 0:
            return between(inner, outer, w) + between(-outer, -inner, w)
        return between(-outer, outer, w)

    first, last = max(-b, off - r), min(b, off + r)
    if last <= first:
        return 0.0
    cuts = {first, last} | {v for v in (-a, a) if first < v < last}
    for R in (a, b):
        lo, hi = max(-R, off - r), min(R, off + r)
        if hi <= lo:
            continue
        for sx in (-1, 1):
            for e in (low, high):
                for sw in (-1, 1):
                    def f(y):
                        return sx * math.sqrt(max((R - y) * (R + y), 0)) * c + sw * math.sqrt(max((r - y + off) * (r + y - off), 0)) - e * s
                    before = None
                    for i in range(401):
                        y = lo + (hi - lo) * (1 - math.cos(math.pi * i / 400)) / 2
                        v = f(y)
                        if before and before[1] * v < 0:
                            l, u, fl = before[0], y, before[1]
                            for _ in range(60):
                                m = (l + u) / 2
                                fm = f(m)
                                if fl * fm <= 0:
                                    u = m
                                else:
                                    l, fl = m, fm
                            cuts.add((l + u) / 2)
                        before = (y, v)
    cuts = sorted(cuts)
    total = 0.0
    for p, q in zip(cuts, cuts[1:]):
        if q - p > 1e-13:
            total += (q - p) / 2 * sum(w * area(q - (q - p) / 2 * d if up else p + (q - p) / 2 * d) for up, d, w in TS)
    return total


def row(tag, b, a, h, r, off, lean, at, L, seam=0, rodseam=0):
    v = overlap(b, a, h, r, off, lean, at)
    if v > 1e-3:
        print(tag, *("%.15g" % x for x in (b, a, h, r, off, lean, at, L, seam, rodseam)), "%.12g" % v, sep="\t")


def main():
    # The bug's part, one thing changed at a time.
    base = dict(b=75, a=65, h=1000, r=50, off=50, lean=13, at=500, L=4000, seam=0, rodseam=0)
    def bug(what, **change):
        row("bug:" + what, **{**base, **change})
    bug("itself")
    for L in (1200, 1400, 1600, 2000, 2500, 3000, 3500, 5000, 6000, 8000):
        bug("length", L=L)
    for seam in (1e-3, 0.01, 0.1, 1, 5, 37, 90, 143, 180, 270):
        bug("tube-seam", seam=seam)
    for seam in (90, 180, 270, 37):
        bug("rod-seam", rodseam=seam)
    for d in (-5, -2, -1, -0.5, -0.1, -0.05, -0.01, -5e-3, -1e-3, -1e-4, 1e-4, 1e-3, 5e-3, 0.01, 0.05, 0.1, 0.5, 1, 2, 5):
        bug("offset", off=50 + d)
    for d in (-1, -0.1, -0.01, 0.01, 0.1, 1):
        bug("radius-and-offset", off=50 + d, r=50 + d)
    for lean in (8, 9, 10, 11, 12, 12.5, 12.9, 12.99, 13.01, 13.1, 13.5, 14, 15, 17, 20, 25, 30, 45, 60, 80):
        bug("lean", lean=lean)
    for h in (800, 900, 950, 990, 996, 997, 998, 999, 1001, 1002, 1002.8, 1003, 1004, 1005, 1010, 1050, 1100, 1500):
        bug("height", h=h, at=h / 2)
    for s in (0.1, 0.2, 0.5, 2):
        bug("scale", b=75 * s, a=65 * s, h=1000 * s, r=50 * s, off=50 * s, at=500 * s, L=4000 * s)
    # The rod's side against the tube's middle plane, at random.
    g = random.Random(24905)
    half = lambda x: round(x * 2) / 2
    rows = []
    while len(rows) < 2000:
        b = half(g.uniform(10, 100))
        a = b - max(1.0, half(g.uniform(1, b / 3)))
        h = float(round(b * g.uniform(1, 14)))
        r = max(1.0, half(g.uniform(0.1, 0.95) * b / 2 if g.random() < 0.5 else g.uniform(0.1, 0.8) * a))
        lean = float(round(g.uniform(5, 89)))
        at = half(h * g.uniform(0.3, 0.7))
        rows.append((b, a, h, r, r, lean, at, 2 * (h + 2 * b + r)))
    for i, v in enumerate(rows):
        row("tangent", *v)
        if i < 500:
            row("tangent-90", *v, seam=90)
            row("tangent-37", *v, seam=37)
    for line in open(sys.argv[1]):
        c = json.loads(line)
        b, h, r = c["outer"], c["height"], c["rod"]
        row("random", b, c["inner"], h, r, c["off"], c["lean"], c["at"], 2 * (h + 2 * b + r))



def again():
    # The bug's part, the rod slid along the tube and drawn from each quarter turn.
    for k in range(-60, 61):
        for seam in (0, 90, 180, 270):
            row("slid-%d" % seam, 75, 65, 1000, 50, 50, 13, 500 + k / 2, 4000, 0, seam)
    # The tangent rods, drawn from the other quarter turns.
    for line in open(sys.argv[2]):
        tag, *v = line.rstrip("\n").split("\t")
        if tag == "tangent":
            for seam in (90, 180, 270):
                v[9] = str(seam)
                print("tangent-rod-%d" % seam, *v, sep="\t")


again() if sys.argv[1] == "again" else main()
