"""Natural frequencies of parts that nothing holds (docs/study/simulation-solver.md, section 3).

`python3 modes.py CCX` solves each part as it is and with its density multiplied by powers of
ten, which divides every frequency by the root of that. The frequencies are printed multiplied
back, so every row of a part should read alike: six of nothing for a free part, then its own.

CalculiX looks for modes near an eigenvalue of 1 (`sigma` in arpack.c), whatever the part's own
are. A free part's stiffness alone has no inverse, and for a small stiff part the 1 is lost in
the rounding of it.
"""

import os
import shutil
import sys

from cases import STEEL, eigenvalues, timoshenko
from fea import Deck, Mesh, run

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
    bar, wide = (100.0, 10.0, 10.0), tuple(10.0**p for p in range(0, 13, 2))
    for name, cells, size, held, count, scales in (
        ("bar, free", (20, 2, 2), bar, False, 14, wide),
        ("bar, free, coarser", (10, 1, 1), bar, False, 14, wide),
        ("bar, free, finer", (40, 4, 4), bar, False, 14, wide),
        ("bar, free, 8 asked for", (20, 2, 2), bar, False, 8, wide),
        ("bar, free, 30 asked for", (20, 2, 2), bar, False, 30, wide),
        ("bar, held at one end", (20, 2, 2), bar, True, 14, wide),
        ("cube of 10, free", (4, 4, 4), (10.0, 10.0, 10.0), False, 14, wide),
        ("bar ten times as big, free", (20, 2, 2), tuple(10 * s for s in bar), False, 14, wide),
        ("bar a hundred times as big, free", (20, 2, 2), tuple(100 * s for s in bar), False, 14, wide),
    ):
        for scale in scales:
            nodes, text = deck(cells, size, held, DENSITY * scale, count)
            ran = run(ccx, text, threads=1, timeout=900)
            hertz = [f * scale**0.5 for f in eigenvalues(ran)] if ran.finished() else []
            told = sorted({line.strip() for line in ran.said.splitlines() if "*WARNING" in line or "*ERROR" in line})
            print(f"{name}, {nodes} nodes, density x {scale:.0e}: {ran.ended()}, {ran.seconds:.1f} s, {told or 'nothing said'}")
            print("   ", " ".join(f"{f:.5g}" for f in hertz[:14]), flush=True)
            shutil.rmtree(ran.directory)


if __name__ == "__main__":
    main()
