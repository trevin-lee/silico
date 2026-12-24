"""The spike's mechanisms in FreeCAD 1.1.3 itself, headless: freecadcmd freecad_probe.py.

Each joint's coordinate systems are given (Detach1, Detach2), so FreeCAD's own placement of
them takes no part; what's shown is AssemblyObject::solve's answer."""

import math
import sys
import traceback

import FreeCAD as App

try:
    import JointObject
except Exception:
    traceback.print_exc()
    sys.stdout.flush()
    raise

V, R, P = App.Vector, App.Rotation, App.Placement
FIXED, REVOLUTE, SLIDER = "Fixed", "Revolute", "Slider"
RAIL = R(V(0, 1, 0), V(0, 0, 1), V(1, 0, 0))


class Case:
    def __init__(self, name):
        self.name = name
        self.doc = App.newDocument("Spike")
        self.asm = self.doc.addObject("Assembly::AssemblyObject", "Assembly")
        self.group = self.asm.newObject("Assembly::JointGroup", "Joints")
        self.parts = {}
        self.joints = []

    def part(self, name, placement=P(), ground=False):
        box = self.asm.newObject("Part::Box", name)
        box.Placement = placement
        self.parts[name] = box
        if ground:
            g = self.group.newObject("App::FeaturePython", "GroundedJoint")
            JointObject.GroundedJoint(g, box)

    def joint(self, name, kind, a, pa, b, pb):
        j = self.group.newObject("App::FeaturePython", name)
        JointObject.Joint(j, JointObject.JointTypes.index(kind))
        j.Detach1 = True
        j.Detach2 = True
        j.Reference1 = [self.parts[a], ["Vertex1", "Vertex1"]]
        j.Reference2 = [self.parts[b], ["Vertex1", "Vertex1"]]
        j.Placement1 = pa
        j.Placement2 = pb
        self.joints.append((j, a, pa, b, pb))
        return j

    def solve(self, starts):
        for name, placement in starts.items():
            self.parts[name].Placement = placement
        code = self.asm.solve()
        print(f"FC {self.name}: solve returned {code}")
        for name, box in self.parts.items():
            p = box.Placement
            z = p.Rotation.multVec(V(0, 0, 1))
            print(f"FC   {name} at {p.Base.x:.9g} {p.Base.y:.9g} {p.Base.z:.9g} z {z.x:.6g} {z.y:.6g} {z.z:.6g}")
        for j, a, pa, b, pb in self.joints:
            i = self.parts[a].Placement * pa
            k = self.parts[b].Placement * pb
            print(f"FC   {j.Name} ({j.JointType}): its two sides {(i.Base - k.Base).Length:.6g} mm apart, axes {math.degrees(i.Rotation.multVec(V(0, 0, 1)).getAngle(k.Rotation.multVec(V(0, 0, 1)))):.6g} degrees, state {j.State}")
        App.closeDocument(self.doc.Name)


def run(f):
    try:
        f()
    except Exception:
        print("FC " + f.__name__ + " raised")
        traceback.print_exc()
    sys.stdout.flush()


def hinge():
    c = Case("hinge")
    c.part("Ground", ground=True)
    c.part("Arm")
    c.joint("Pin", REVOLUTE, "Ground", P(), "Arm", P())
    c.solve({"Arm": P(V(3, -2, 5), R(V(0, 0, 1), 30) * R(V(1, 0, 0), 10))})


def door(name, second, start=P(V(2, 1, -3), R(V(0, 0, 1), 25) * R(V(0, 1, 0), 4))):
    c = Case(name)
    c.part("Frame", ground=True)
    c.part("Door")
    c.joint("Lower", REVOLUTE, "Frame", P(), "Door", P())
    c.joint("Upper", REVOLUTE, "Frame", P(V(0, 0, 100), R()), "Door", P(second, R()))
    c.solve({"Door": start})


def doors():
    door("door", V(0, 0, 100))
    door("door-half-mm-out", V(0.5, 0, 100))
    door("door-10-mm-out", V(10, 0, 100))
    door("door-10-mm-out-from-shut", V(10, 0, 100), P())
    door("door-short", V(0, 0, 90))


def fixed_twice():
    c = Case("fixed-twice")
    c.part("Ground", ground=True)
    c.part("Block")
    c.joint("At0", FIXED, "Ground", P(), "Block", P())
    c.joint("At10", FIXED, "Ground", P(V(10, 0, 0), R()), "Block", P())
    c.solve({"Block": P(V(4, 1, 0), R())})


def links(name, p, q):
    c = Case(name)
    c.part("Ground", ground=True)
    c.part("First")
    c.part("Second")
    c.joint("A", REVOLUTE, "Ground", P(), "First", P())
    c.joint("B", REVOLUTE, "First", P(V(p, 0, 0), R()), "Second", P())
    c.joint("C", REVOLUTE, "Second", P(V(q, 0, 0), R()), "Ground", P(V(100, 0, 0), R()))
    up = math.degrees(math.atan2(20, 50))
    c.solve({"First": P(V(), R(V(0, 0, 1), up)), "Second": P(V(50, 20, 0), R(V(0, 0, 1), -up))})


def linkages():
    links("links-too-short", 30, 40)
    links("links-elbow-up", 70, 70)


def limited():
    c = Case("slider-limit-solve")
    c.part("Rail", ground=True)
    c.part("Block")
    j = c.joint("Slide", SLIDER, "Rail", P(V(), RAIL), "Block", P(V(), RAIL))
    j.EnableLengthMax = True
    j.LengthMax = 5
    c.solve({"Block": P(V(10, 4, 3), R())})


def backwards():
    c = Case("fixed-turned-100")
    c.part("Ground", ground=True)
    c.part("Block")
    c.joint("Fix", FIXED, "Ground", P(), "Block", P())
    c.solve({"Block": P(V(1, 2, 3), R(V(0, 0, 1), 100))})


# Two corners at one point, asked to be 10 mm apart. Last, as the solver may end the process.
def together():
    c = Case("distance-from-coincident")
    c.part("Ground", ground=True)
    c.part("Block")
    j = c.joint("Apart", "Distance", "Ground", P(), "Block", P())
    j.Distance = 10
    c.solve({"Block": P()})


for f in (hinge, doors, fixed_twice, linkages, limited, backwards, together):
    run(f)
print("FC done")
