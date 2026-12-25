"""Writes one cube used N times straight in one root, at N places, for each N: DIR N..."""
import os, sys
sys.argv, args = [sys.argv[0], "/tmp/none"], sys.argv[1:]
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "big.py")).read()
exec(src[:src.index("d = sys.argv[1]")])


def flat(path, n):
    f = File(path)
    f_close, f.f.close = f.f.close, lambda: None
    s = f.shell(corners((0, 0, 0), 10), FACES)
    brep = f.add(f"MANIFOLD_SOLID_BREP('',#{s})")
    f.close([brep])
    # Taken back: the end of the data section.
    f.f.flush()
    f.f.seek(f.f.tell() - len("ENDSEC;\nEND-ISO-10303-21;\n"))
    text = open(path).read().split("\n")
    find = lambda kind: [int(l[1:l.index(" ")]) for l in text if l.startswith("#") and l.split(" = ", 1)[1].startswith(kind)][0]
    rep, form, dc = find("ADVANCED_BREP_SHAPE_REPRESENTATION"), find("PRODUCT_DEFINITION_FORMATION"), find("PRODUCT_DEFINITION_CONTEXT")
    part, pc = find("PRODUCT_DEFINITION("), find("PRODUCT_CONTEXT")
    ctx = [l for l in text if l.startswith(f"#{rep} ")][0].rsplit("#", 1)[1].rstrip(");")
    origin = f.add(f"AXIS2_PLACEMENT_3D('',#{f.point((0, 0, 0))},#{f.direction((0, 0, 1))},#{f.direction((1, 0, 0))})")
    root_rep = f.add(f"SHAPE_REPRESENTATION('',(#{origin}),#{ctx})")
    product = f.add(f"PRODUCT('Root','Root','',(#{pc}))")
    form = f.add(f"PRODUCT_DEFINITION_FORMATION('','',#{product})")
    root = f.add(f"PRODUCT_DEFINITION('design','',#{form},#{dc})")
    of = f.add(f"PRODUCT_DEFINITION_SHAPE('','',#{root})")
    f.add(f"SHAPE_DEFINITION_REPRESENTATION(#{of},#{root_rep})")
    z, x = f.direction((0, 0, 1)), f.direction((1, 0, 0))
    for i in range(n):
        to = f.add(f"AXIS2_PLACEMENT_3D('',#{f.point((20 * (i % 100), 20 * (i // 100), 0))},#{z},#{x})")
        by = f.add(f"ITEM_DEFINED_TRANSFORMATION('','',#{origin},#{to})")
        use = f.add(f"NEXT_ASSEMBLY_USAGE_OCCURRENCE('{i}','','',#{root},#{part},$)")
        placed = f.add(f"PRODUCT_DEFINITION_SHAPE('','',#{use})")
        tie = f.add(f"(REPRESENTATION_RELATIONSHIP('','',#{rep},#{root_rep})REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{by})SHAPE_REPRESENTATION_RELATIONSHIP())")
        f.add(f"CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{tie},#{placed})")
    f.f.write("ENDSEC;\nEND-ISO-10303-21;\n")
    f_close()


os.makedirs(args[0], exist_ok=True)
for n in map(int, args[1:]):
    flat(f"{args[0]}/flat{n}.stp", n)
