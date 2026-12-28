# The reproducer in the OCCT report's draft, as it's given there.
import Part
from FreeCAD import Vector as V
O, Z = V(0, 0, 0), V(0, 0, 1)
tube = Part.makeCylinder(75, 1000, V(0, 0, -500)).cut(Part.makeCylinder(65, 1200, V(0, 0, -600)))
for turn in (0, 90, 180, 270):
    rod = Part.makeCylinder(50, 4000, V(0, 0, -2000))
    rod.rotate(O, Z, turn)         # where the rod's seam is
    rod.rotate(O, V(0, 1, 0), 13)  # its lean, in the plane y = 0
    rod.translate(V(0, 50, 0))     # its side touches the plane y = 0
    for fuzzy in (0.0, 1e-6, 1e-5, 1e-4, 1e-3, 4e-3):
        cut, common = tube.cut([rod], fuzzy), tube.common([rod], fuzzy)
        bore = sum(f.Area for f in cut.Faces if abs(getattr(f.Surface, "Radius", 0) - 65) < 1e-6)
        print("P", turn, fuzzy, round(cut.Volume), cut.isValid(), round(common.Volume), round(bore), len(cut.Faces), flush=True)
