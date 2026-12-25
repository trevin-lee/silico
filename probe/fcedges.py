# FreeCAD 1.1.3's own directions on a PartDesign Pad and Pocket of each side type: a side
# edge's first and last vertices, and a hole wall's axis.
import FreeCAD, Part
V = FreeCAD.Vector
def sketch(body, name, pts, circle=None):
    s = body.newObject('Sketcher::SketchObject', name); plane = [f for f in body.Origin.OriginFeatures if f.Role == 'XY_Plane'][0]
    s.AttachmentSupport = (plane, ['']); s.MapMode = 'FlatFace'
    for a, b in zip(pts, pts[1:] + pts[:1]): s.addGeometry(Part.LineSegment(V(*a, 0), V(*b, 0)), False)
    if circle: s.addGeometry(Part.Circle(V(circle[0], circle[1], 0), V(0, 0, 1), circle[2]), False)
    return s
def show(tag, shape, x, y):
    for e in shape.Edges:
        a, b = e.firstVertex().Point, e.lastVertex().Point
        if len(e.Vertexes) == 2 and abs(a.x - x) + abs(b.x - x) + abs(a.y - y) + abs(b.y - y) < 1e-6: print('FCEDGE', tag, tuple(a), tuple(b), flush=True)
    for f in shape.Faces:
        if f.Surface.TypeId == 'Part::GeomCylinder': print('FCAXIS', tag, tuple(f.Surface.Axis), flush=True)
def rect(x, y, w, h): return [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
for kind, side, l, l2, rev in [('Pad', 'One side', 10, 5, False), ('Pad', 'One side', 10, 5, True), ('Pad', 'Symmetric', 10, 5, False), ('Pad', 'Two sides', 10, 5, False), ('Pad', 'Two sides', 10, 5, True), ('Pocket', 'One side', 4, 3, True), ('Pocket', 'Two sides', 3, 4, False), ('Pocket', 'Two sides', 4, 3, True)]:
    doc = FreeCAD.newDocument('e'); body = doc.addObject('PartDesign::Body', 'Body')
    if kind == 'Pad': o = body.newObject('PartDesign::Pad', 'P'); o.Profile = sketch(body, 'S', rect(0, 0, 40, 20), (20, 10, 5)); at = (0, 0)
    else:
        b = body.newObject('PartDesign::Pad', 'B'); b.Profile = sketch(body, 'S', rect(0, 0, 40, 20)); b.Length = 10; b.Refine = False; doc.recompute()
        o = body.newObject('PartDesign::Pocket', 'Q'); o.Profile = sketch(body, 'T', rect(10, 5, 10, 10)); at = (10, 5)
    o.SideType = side; o.Type = 'Length'
    if side == 'Two sides': o.Type2 = 'Length'
    o.Length = l; o.Length2 = l2; o.Reversed = rev; o.Refine = False; doc.recompute()
    tag = '%s, %s, %s and %s%s: %s, z %.9g to %.9g, volume %.9g' % (kind, side, l, l2, ', reversed' if rev else '', o.getStatusString(), o.Shape.BoundBox.ZMin, o.Shape.BoundBox.ZMax, o.Shape.Volume)
    show(tag, o.Shape, *at); FreeCAD.closeDocument('e')
