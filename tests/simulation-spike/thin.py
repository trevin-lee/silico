"""The balance's constants on ccx's own solves of thin parts (docs/design/simulation.md, 7.4 and
W5): `python3 thin.py CCX`, a row for each part, how many roundings its worst force and its
supports miss by, and what rounding is worth over its load."""

import math
import os
import shutil
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "simulation"))
from cases import doubled, static
from fea import Deck, Mesh, misses, num, read_frd_doubles, run

FAR = (1000.0, 1000.0, 1000.0)
HERE = (0.0, 0.0, 0.0)
PARTS = [
    ((60.0, 40.0, 30.0), (6, 4, 3), HERE), ((60.0, 40.0, 30.0), (12, 8, 6), HERE), ((60.0, 40.0, 30.0), (24, 16, 12), HERE),
    ((60.0, 40.0, 30.0), (12, 8, 6), FAR), ((300.0, 100.0, 1.0), (30, 10, 1), HERE),
    ((300.0, 20.0, 1.0), (60, 4, 1), HERE), ((300.0, 20.0, 1.0), (120, 8, 2), HERE), ((300.0, 20.0, 1.0), (60, 4, 1), FAR),
    ((300.0, 12.0, 0.3), (60, 4, 1), HERE), ((300.0, 12.0, 0.3), (200, 8, 1), HERE), ((300.0, 12.0, 0.3), (200, 8, 1), FAR),
    ((1000.0, 10.0, 1.0), (200, 2, 1), HERE), ((500.0, 10.0, 0.2), (100, 2, 1), HERE), ((500.0, 10.0, 0.2), (200, 4, 1), HERE),
]


def main():
    ccx = shutil.which(sys.argv[1]) or os.path.abspath(sys.argv[1])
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
            missed = {k if isinstance(k, str) else " by ".join(k): float(f"{v:.3g}") for k, v in misses(text, found).items()}
            down = max(math.hypot(*u) for u in found["DISP"].values()) / (0.01 * depth)
            print(f"{size} {cells} at {at[0]:g}, nu {poisson}: {len(mesh.xyz)} nodes, {ran.seconds:.1f} s, moves {down:.4f} of the beam's, {missed}", flush=True)
            shutil.rmtree(ran.directory)


if __name__ == "__main__":
    main()
