"""Natural frequencies of parts that nothing holds (docs/study/simulation-solver.md, section 3).

`python3 modes.py CCX` solves each part as it is and with its density multiplied by powers of
ten, which divides every frequency by the root of that. The frequencies are printed multiplied
back, so every row of a part should read alike: six of nothing for a free part, then its own.

CalculiX finds the modes nearest an eigenvalue of 1 (`sigma` in arpack.c), which is 0.16 Hz,
whatever the part's own are. So the modes it gives are the lowest only if the greatest of them
is well over 2: scale the density too far and it's others that come back, with nothing said.
The other way, a free part's stiffness alone has no inverse, and for a small enough part the 1
is lost in the rounding of it. CalculiX gave the right frequencies there all the same.
"""

import os
import shutil
import sys

from cases import STEEL, timoshenko
from fea import Deck, Mesh, read_dat, run

DENSITY = 7.85e-9


def deck(cells, size, held, density, count):
    mesh = Mesh(cells, lambda *at: tuple(a * s for a, s in zip(at, size)), "C3D10")
    made = Deck(mesh).material(STEEL, 0.3, density)
    if held:
        made.nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
    return len(mesh.xyz), made.add("*STEP", "*FREQUENCY", str(count), "*NODE FILE", "U", "*END STEP").text()


def main():
    ccx = shutil.which(sys.argv[1]) or os.path.abspath(sys.argv[1])
    print("the 100 mm bar held at one end, by hand:", round(timoshenko(STEEL, 0.3, DENSITY, 100.0, 10.0), 2), "Hz")
    print("and free, by hand (Timoshenko's beam): 5134.86 and 13356.76 Hz, each twice")
    bar, cube = (100.0, 10.0, 10.0), (10.0, 10.0, 10.0)
    small = lambda part, by: tuple(s * by for s in part)
    tens = lambda low, high: [10.0**p for p in range(low, high + 1, 2)]
    for name, cells, size, held, count, scales in (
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
    ):
        for scale in scales:
            nodes, text = deck(cells, size, held, DENSITY * scale, count)
            ran = run(ccx, text, threads=1, timeout=900)
            # `mode, eigenvalue, rad/time, cycles/time, imaginary`.
            rows = [row for row in read_dat(ran.path(".dat")) if len(row) == 5 and row[0] == int(row[0]) and row[1] == row[1]][:count] if ran.finished() else []
            told = sorted({line.strip() for line in ran.said.splitlines() if "*WARNING" in line or "*ERROR" in line})
            print(f"{name}, {nodes} nodes, density x {scale:.0e}: {ran.ended()}, {ran.seconds:.1f} s, {told or 'nothing said'}")
            print("    Hz:", " ".join(f"{row[3] * scale**0.5:.5g}" for row in rows))
            print("    eigenvalues as solved:", " ".join(f"{row[1]:.2g}" for row in rows[:8]), "to", *(f"{row[1]:.3g}" for row in rows[-1:]), flush=True)
            shutil.rmtree(ran.directory)


if __name__ == "__main__":
    main()
