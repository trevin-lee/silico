"""Holds the four-bar's and the parallelogram's steps to their closed forms: check.py <results>."""

import math
import re
import sys

section, sections = None, {}
for line in open(sys.argv[1]):
    if line.startswith("### "):
        section = line.split()[1]
        sections[section] = []
    elif section:
        sections[section].append(line)

number = r"(-?[\d.]+(?:e[-+]?\d+)?|-?nan|-?inf)"


def meet(bx, by, b, c, d, side):
    """C, where the circle about B of radius b meets that about (d, 0) of radius c."""
    ex, ey = d - bx, -by
    l = math.hypot(ex, ey)
    x = (l * l + b * b - c * c) / (2 * l)
    h = math.sqrt(b * b - x * x) * side
    return bx + (x * ex - h * ey) / l, by + (x * ey + h * ex) / l


for name in ("fourbar-turn", "fourbar-motion"):
    worst, closed, other, count = 0, 0, 0, 0
    for line in sections.get(name, []):
        m = re.search(rf"crank {number} {number} C {number} {number} B {number} {number}", line)
        if not m:
            continue
        x, y, cx, cy, bx, by = map(float, m.groups())
        count += 1
        ex, ey = meet(40 * x, 40 * y, 100, 80, 100, 1)
        fx, fy = meet(40 * x, 40 * y, 100, 80, 100, -1)
        off = math.hypot(cx - ex, cy - ey)
        if math.hypot(cx - fx, cy - fy) < off:
            other += 1
        worst = max(worst, off)
        want = re.search(r"step (\d+)", line)
        if want:
            a = math.radians(int(want.group(1)))
            closed = max(closed, math.hypot(x - math.cos(a), y - math.sin(a)))
    print(f"{name}: {count} steps, C at most {worst:.3g} mm from the closed form, on the other branch {other} times, the crank at most {closed:.3g} from where it was dragged")

far = 0
flips = []
for line in sections.get("parallelogram-turn", []):
    m = re.search(rf"step (\d+) .*coupler {number} {number} residual", line)
    if m:
        angle, x, y = int(m.group(1)), float(m.group(2)), float(m.group(3))
        off = math.hypot(x - 1, y)
        far = max(far, off)
        if off > 1e-6:
            flips.append(angle)
print(f"parallelogram-turn: coupler at most {far:.3g} from level; not level at {flips[:20]}")
