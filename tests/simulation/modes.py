"""Natural frequencies of parts that nothing holds (docs/study/simulation-solver.md, section 3).

`python3 modes.py CCX` solves each part as it is and with its density multiplied by powers of
ten, which divides every frequency by the root of that. The frequencies are printed multiplied
back, so every row of a part should read alike: six of nothing for a free part, then its own,
within 1% of a beam's by hand where it is one, and as the same shape's of another size. It fails
if a row whose greatest eigenvalue is over 10 doesn't, and counts those under it: they may be
wrong, and some are.

CalculiX finds the modes nearest an eigenvalue of 1 (`sigma` in arpack.c), which is 0.16 Hz,
whatever the part's own are. So the modes it gives are the lowest only if the greatest of them
is well over 2: scale the density too far and it's others that come back, with nothing said.
The other way, a free part's stiffness alone has no inverse, and for a small enough part the 1
is lost in the rounding of it. CalculiX gave the right frequencies there all the same.
"""

import math
import os
import shutil
import sys

from cases import STEEL, timoshenko
from fea import Deck, Mesh, read_dat, run

DENSITY = 7.85e-9
SOLID, RUBBER = (STEEL, 0.3, DENSITY), (1.0, 0.0, 1.1e-9)


def deck(cells, size, held, stuff, scale, count):
    young, poisson, density = stuff
    mesh = Mesh(cells, lambda *at: tuple(a * s for a, s in zip(at, size)), "C3D10")
    made = Deck(mesh).material(young, poisson, density * scale)
    if held:
        made.nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
    return len(mesh.xyz), made.add("*STEP", "*FREQUENCY", str(count), "*NODE FILE", "U", "*END STEP").text()


def main():
    ccx = shutil.which(sys.argv[1]) or os.path.abspath(sys.argv[1])
    by_hand = lambda free, count: ", ".join(f"{f:.2f}" for f in timoshenko(STEEL, 0.3, DENSITY, 100.0, 10.0, free, count))
    print(f"the 100 mm bar held at one end, by hand: {by_hand(False, 1)} Hz, and free, {by_hand(True, 2)}, each twice")
    # Bernoulli's thin beams, 0.5 (z/L)^2 / pi sqrt(EI / rho A), z their equations' first roots.
    thin = lambda z, stuff, long, thick: 0.5 * (z / long) ** 2 / math.pi * math.sqrt(stuff[0] * thick**2 / 12 / stuff[2])
    soft, free = [thin(z, RUBBER, 400.0, 1.0) for z in (1.875104, 4.694091)], thin(4.730041, SOLID, 1000.0, 1.0)
    print(f"the rubber strip held at one end, by hand: {soft[0]:.4g}, {soft[1]:.4g} Hz; the thin steel strip, free: {free:.5g} Hz")
    known, wrong, under = {}, 0, 0
    bar, cube = (100.0, 10.0, 10.0), (10.0, 10.0, 10.0)
    small = lambda part, by: tuple(s * by for s in part)
    # As it is first, for the others to be held to.
    tens = lambda low, high: sorted((10.0**p for p in range(low, high + 1, 2)), key=lambda scale: scale != 1.0)
    beam = lambda size, held: [f for f in timoshenko(STEEL, 0.3, DENSITY, *size[:2], not held, 1 if held else 2) for _ in range(2)]
    # A soft held part, whose first mode is further from an eigenvalue of 1 than its second.
    parts = [(f"rubber strip, held, {n} asked for", (80, 4, 1), (400.0, 20.0, 1.0), True, n, [1.0], RUBBER, soft) for n in (1, 2, 4)]
    parts += [(f"thin strip, free, {n} asked for", (200, 2, 1), (1000.0, 10.0, 1.0), False, n, [1.0, 1e5], SOLID, [free]) for n in (7, 14)]
    for name, cells, size, held, count, scales, stuff, first in [(*part, SOLID, beam(part[2], part[3]) if part[0].startswith("bar") else []) for part in (
        ("bar, free", (20, 2, 2), bar, False, 14, tens(-12, 12)),
        ("bar, free, 8 asked for", (20, 2, 2), bar, False, 8, tens(8, 12)),
        ("bar, free, finer", (40, 4, 4), bar, False, 14, tens(-8, 10)),
        ("bar, free, finest", (80, 8, 8), bar, False, 14, [1.0]),
        ("bar, held at one end", (20, 2, 2), bar, True, 14, tens(-12, 12)),
        ("cube of 10, free", (4, 4, 4), cube, False, 14, tens(0, 12)),
        ("cube of 10, free, finer", (8, 8, 8), cube, False, 14, tens(0, 6)),
        ("cube of 1, free", (8, 8, 8), small(cube, 0.1), False, 14, tens(0, 6)),
        ("cube of 0.1, free", (8, 8, 8), small(cube, 0.01), False, 14, tens(0, 6)),
        ("bar of 1 x 0.1 x 0.1, free", (40, 4, 4), small(bar, 0.01), False, 14, tens(0, 6)),
        ("bar ten times as big, free", (20, 2, 2), small(bar, 10), False, 14, tens(0, 10)),
        ("bar a hundred times as big, free", (20, 2, 2), small(bar, 100), False, 14, tens(0, 8)),
    )] + parts:
        for scale in scales:
            nodes, text = deck(cells, size, held, stuff, scale, count)
            ran = run(ccx, text, threads=1, timeout=900)
            # `mode, eigenvalue, rad/time, cycles/time, imaginary`.
            rows = [row for row in read_dat(ran.path(".dat")) if len(row) == 5 and row[0] == int(row[0]) and row[1] == row[1]][:count] if ran.finished() else []
            told = sorted({line.strip() for line in ran.said.splitlines() if "*WARNING" in line or "*ERROR" in line})
            print(f"{name}, {nodes} nodes, density x {scale:.0e}: {ran.ended()}, {ran.seconds:.1f} s, {told or 'nothing said'}")
            print("    Hz:", " ".join(f"{row[3] * scale**0.5:.5g}" for row in rows))
            print("    eigenvalues as solved:", " ".join(f"{row[1]:.2g}" for row in rows[:8]), "to", *(f"{row[1]:.3g}" for row in rows[-1:]), flush=True)
            shutil.rmtree(ran.directory)
            # The rigid motions first, their eigenvalues no more than a ten-thousandth of the first
            # one's past them. A thin part's are the largest, the solve's rounding against how
            # little it takes to bend it.
            hertz, rigid = [row[3] * scale**0.5 for row in rows], 0 if held else 6
            alike = ran.sound() and len(hertz) == count and all(abs(row[1]) < 1e-4 * rows[rigid][1] for row in rows[:rigid])
            alike = alike and all(abs(f / g - 1) < 0.01 for f, g in zip(hertz[rigid:], first))
            # A frequency goes as one over the part's size.
            shape, own = (cells, held, *(round(s / size[0], 6) for s in size)), [f * size[0] for f in hertz[rigid:]]
            alike = alike and all(abs(f / g - 1) < 1e-3 for f, g in zip(own, known.get(shape, own)))
            if alike and scale == 1.0 and rows[-1][1] > 10:
                known.setdefault(shape, own)
            if rows and rows[-1][1] <= 10:
                under += not alike
            elif not alike:
                wrong += 1
                print("    WRONG", flush=True)
    print(f"{wrong} wrong of those over 10; {under} wrong of those under it")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
