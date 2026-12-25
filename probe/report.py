# The reproducer for the report on OCCT's corner search, as it'll be printed there.
import math, Part
from FreeCAD import Vector as V
arc = Part.Arc(V(9, 0, -7), V(10, 0, 0), V(9, 0, 7)).toShape()
rest = Part.makePolygon([V(9, 0, 7), V(0, 0, 7), V(0, 0, -7), V(9, 0, -7)]).Edges
knob = Part.Face(Part.Wire([arc] + rest)).revolve(V(), V(0, 0, 1), 360)
for off in (0.0, 0.00003, 0.00004, 0.00005, 0.00006, 0.00008, 0.0001, -0.00005, -0.00007):
    block = Part.makeBox(24, 12, 20, V(-12, -off, -10))
    right = knob.fuse(block, 0.0).Volume
    for fuzzy in (1e-7, 1e-5, 2e-5, 3.8e-5, 5e-5):
        joined = knob.fuse(block, fuzzy)
        print('REPORT', off, fuzzy, round(knob.Volume, 4), round(right, 4), round(joined.Volume, 4), len(joined.Solids), joined.isValid(), flush=True)
print('REPORT automatic', round(knob.fuse(Part.makeBox(24, 12, 20, V(-12, -0.00005, -10)), -1.0).Volume, 4), flush=True)
