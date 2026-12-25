"""The balance's two constants on thin parts (docs/design/simulation.md, 7.4; cases.py).

`python3 thin.py CCX`: a line for each part, held at one end and pushed down at the other, of how
far its movement is from a thin beam's, how many roundings its worst force and its supports miss
by, and what rounding is worth over its load. A few minutes. It fails if a solve misses by more
than cases.py allows; and if rounding is worth more than that allows in a part whose movement is
right, or less in one whose movement is wrong by as much.
"""

import math
import os
import shutil
import sys

from cases import MOST_MISS, MOST_ROUNDING, doubled, static
from fea import Deck, Mesh, misses, num, read_frd_doubles, run

HERE, FAR = (0.0, 0.0, 0.0), (1000.0, 1000.0, 1000.0)
# Length, width, and depth; the elements along each; and where it stands.
PARTS = [
    ((60.0, 40.0, 30.0), (6, 4, 3), HERE), ((60.0, 40.0, 30.0), (12, 8, 6), HERE), ((60.0, 40.0, 30.0), (24, 16, 12), HERE),
    ((60.0, 40.0, 30.0), (12, 8, 6), FAR), ((300.0, 100.0, 1.0), (30, 10, 1), HERE),
    ((300.0, 20.0, 1.0), (60, 4, 1), HERE), ((300.0, 20.0, 1.0), (120, 8, 2), HERE), ((300.0, 20.0, 1.0), (60, 4, 1), FAR),
    ((300.0, 12.0, 0.3), (60, 4, 1), HERE), ((300.0, 12.0, 0.3), (200, 8, 1), HERE), ((300.0, 12.0, 0.3), (200, 8, 1), FAR),
    ((1000.0, 10.0, 1.0), (200, 2, 1), HERE), ((500.0, 10.0, 0.2), (100, 2, 1), HERE), ((500.0, 10.0, 0.2), (200, 4, 1), HERE),
]


def main():
    ccx, good = shutil.which(sys.argv[1]) or os.path.abspath(sys.argv[1]), True
    for size, cells, at in PARTS:
        for poisson in (0.0, 0.3):
            mesh = Mesh(cells, lambda *uvw: tuple(o + s * t for o, s, t in zip(at, size, uvw)), "C3D10")
            deck = Deck(mesh).material(210000.0, poisson).nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
            # A hundredth of its depth down at its end, by a thin beam's formula.
            length, width, depth = size
            force = 0.01 * depth * 3 * 210000.0 * width * depth**3 / 12 / length**3
            text = doubled(static(deck, "*CLOAD", *(f"{n}, 3, {num(-f)}" for n, f in mesh.shared(mesh.plane(0, 1), force).items() if f)))
            ran = run(ccx, text, threads=1, timeout=600)
            found, _ = read_frd_doubles(ran.path(".frd"))
            missed = misses(text, found)
            rounding, down = missed.pop("rounding"), max(math.hypot(*u) for u in found["DISP"].values()) / (0.01 * depth)
            sound = ran.sound() and max(missed.values()) <= MOST_MISS
            # Thin, and with nothing for the wall to stop from thinning, it's the formula's to well
            # within what's allowed here, so what it's off by more is rounding.
            if poisson == 0 and length >= 100 * depth:
                sound &= (abs(down - 1) > MOST_ROUNDING) == (rounding > MOST_ROUNDING)
            good &= sound
            worst = {" by ".join(what): float(f"{by:.3g}") for what, by in missed.items()}
            print(f"{size} {cells} at {at[0]:g}, nu {poisson}: {len(mesh.xyz)} nodes, {ran.seconds:.1f} s, moves {down:.4f} of a thin beam's, {worst}, rounding {rounding:.3g} of the load{'' if sound else ': WRONG'}", flush=True)
            shutil.rmtree(ran.directory)
    sys.exit(not good)


if __name__ == "__main__":
    main()
