"""Writes large STEP files of known volume to DIR: many blocks, an n-gon prism, many voids."""
import math, os, sys

HEAD = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n"


class File:
    def __init__(self, path):
        self.f = open(path, "w")
        self.f.write(HEAD)
        self.n = 0

    def add(self, text):
        self.n += 1
        self.f.write(f"#{self.n} = {text};\n")
        return self.n

    def point(self, p):
        return self.add("CARTESIAN_POINT('',(%.12E,%.12E,%.12E))" % tuple(p))

    def direction(self, d):
        return self.add("DIRECTION('',(%.16E,%.16E,%.16E))" % tuple(d))

    def shell(self, corners, faces, kind="CLOSED_SHELL"):
        v = [self.add(f"VERTEX_POINT('',#{self.point(p)})") for p in corners]
        edges = {}

        def edge(a, b):
            if (b, a) in edges:
                return edges[(b, a)], ".F."
            if (a, b) not in edges:
                d = [corners[b][i] - corners[a][i] for i in range(3)]
                l = math.sqrt(sum(x * x for x in d))
                vec = self.add(f"VECTOR('',#{self.direction([x / l for x in d])},1.)")
                line = self.add(f"LINE('',#{self.point(corners[a])},#{vec})")
                edges[(a, b)] = self.add(f"EDGE_CURVE('',#{v[a]},#{v[b]},#{line},.T.)")
            return edges[(a, b)], ".T."

        out = []
        for face in faces:
            oriented = []
            for a, b in zip(face, face[1:] + face[:1]):
                e, way = edge(a, b)
                oriented.append(self.add(f"ORIENTED_EDGE('',*,*,#{e},{way})"))
            loop = self.add("EDGE_LOOP('',(%s))" % ",".join(f"#{i}" for i in oriented))
            bound = self.add(f"FACE_OUTER_BOUND('',#{loop},.T.)")
            a, b = corners[face[0]], corners[face[1]]
            # Newell's normal, over every corner.
            n = [0.0] * 3
            for i in range(len(face)):
                p, q = corners[face[i]], corners[face[(i + 1) % len(face)]]
                n[0] += (p[1] - q[1]) * (p[2] + q[2])
                n[1] += (p[2] - q[2]) * (p[0] + q[0])
                n[2] += (p[0] - q[0]) * (p[1] + q[1])
            l = math.sqrt(sum(x * x for x in n))
            n = [x / l for x in n]
            x = [b[i] - a[i] for i in range(3)]
            l = math.sqrt(sum(t * t for t in x))
            x = [t / l for t in x]
            place = self.add(f"AXIS2_PLACEMENT_3D('',#{self.point(a)},#{self.direction(n)},#{self.direction(x)})")
            plane = self.add(f"PLANE('',#{place})")
            out.append(self.add(f"ADVANCED_FACE('',(#{bound}),#{plane},.T.)"))
        return self.add("%s('',(%s))" % (kind, ",".join(f"#{i}" for i in out)))

    def close(self, items):
        mm = self.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))")
        rad = self.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))")
        sr = self.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())")
        unc = self.add(f"UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#{mm},'distance_accuracy_value','')")
        ctx = self.add(f"(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr}))REPRESENTATION_CONTEXT('',''))")
        rep = self.add("ADVANCED_BREP_SHAPE_REPRESENTATION('',(%s),#%d)" % (",".join(f"#{i}" for i in items), ctx))
        app = self.add("APPLICATION_CONTEXT('')")
        pc = self.add(f"PRODUCT_CONTEXT('',#{app},'mechanical')")
        product = self.add(f"PRODUCT('Big','Big','',(#{pc}))")
        form = self.add(f"PRODUCT_DEFINITION_FORMATION('','',#{product})")
        dc = self.add(f"PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')")
        pd = self.add(f"PRODUCT_DEFINITION('design','',#{form},#{dc})")
        pds = self.add(f"PRODUCT_DEFINITION_SHAPE('','',#{pd})")
        self.add(f"SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})")
        self.f.write("ENDSEC;\nEND-ISO-10303-21;\n")
        self.f.close()


FACES = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]


def corners(at, size):
    x, y, z = at
    return [(x, y, z), (x + size, y, z), (x + size, y + size, z), (x, y + size, z),
            (x, y, z + size), (x + size, y, z + size), (x + size, y + size, z + size), (x, y + size, z + size)]


def blocks(path, n):
    f = File(path)
    items = []
    for i in range(n):
        s = f.shell(corners((20 * (i % 40), 20 * (i // 40), 0), 10), FACES)
        items.append(f.add(f"MANIFOLD_SOLID_BREP('',#{s})"))
    f.close(items)


def prism(path, n):
    f = File(path)
    ring = [(100 * math.cos(2 * math.pi * i / n), 100 * math.sin(2 * math.pi * i / n)) for i in range(n)]
    c = [(x, y, 0.0) for x, y in ring] + [(x, y, 10.0) for x, y in ring]
    faces = [list(range(n - 1, -1, -1)), list(range(n, 2 * n))]
    faces += [[i, (i + 1) % n, n + (i + 1) % n, n + i] for i in range(n)]
    f.close([f.add(f"MANIFOLD_SOLID_BREP('',#{f.shell(c, faces)})")])


def voids(path, k):
    f = File(path)
    outer = f.shell(corners((0, 0, 0), 10.0 * k), FACES)
    inner = []
    for i in range(k ** 3):
        at = (3 + 10 * (i % k), 3 + 10 * (i // k % k), 3 + 10 * (i // k // k))
        s = f.shell(corners(at, 4), FACES)
        inner.append(f.add(f"ORIENTED_CLOSED_SHELL('',*,#{s},.F.)"))
    f.close([f.add("BREP_WITH_VOIDS('',#%d,(%s))" % (outer, ",".join(f"#{i}" for i in inner)))])


d = sys.argv[1]
os.makedirs(d, exist_ok=True)
blocks(d + "/blocks250.stp", 250)
blocks(d + "/blocks1000.stp", 1000)
prism(d + "/prism500.stp", 500)
prism(d + "/prism2000.stp", 2000)
prism(d + "/prism8000.stp", 8000)
voids(d + "/voids216.stp", 6)
voids(d + "/voids1000.stp", 10)
voids(d + "/voids3375.stp", 15)


def points(path, n):
    f = File(path)
    for i in range(n):
        f.point((i * 0.001, i * 0.002, 1.0))
    s = f.shell(corners((0, 0, 0), 10), FACES)
    f.close([f.add(f"MANIFOLD_SOLID_BREP('',#{s})")])


points(d + "/points1m.stp", 1000000)
