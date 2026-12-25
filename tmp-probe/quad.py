"""Files whose walks were quadratic until round 5: DIR."""
import os, re, sys
here = os.path.dirname(os.path.abspath(__file__))
d = sys.argv[1]
src = open(os.path.join(here, "flat.py")).read()
exec(src.split("\nfor ")[0] if "\nfor " in src else src)
os.makedirs(d, exist_ok=True)
base = os.path.join(d, "base.stp")
flat(base, 1)
text = open(base).read()
END = "ENDSEC;\nEND-ISO-10303-21;\n"
assert text.endswith(END)
body = text[:-len(END)]
last = max(int(n) for n in re.findall(r"^#(\d+)", body, re.M))
find = lambda kind: re.findall(rf"^#(\d+) = {re.escape(kind)}", body, re.M)[0]
shell, rep = find("CLOSED_SHELL"), find("ADVANCED_BREP_SHAPE_REPRESENTATION")
of = find("PRODUCT_DEFINITION_SHAPE")
form, dc = find("PRODUCT_DEFINITION_FORMATION"), find("PRODUCT_DEFINITION_CONTEXT")


def write(name, make, body=body):
    lines, n = [], [last]

    def add(entity):
        n[0] += 1
        lines.append(f"#{n[0]} = {entity};\n")
        return n[0]

    body = make(add) or body
    open(os.path.join(d, name), "w").write(body + "".join(lines) + END)


def frame(add):
    at, z, x = add("CARTESIAN_POINT('',(0.,0.,0.))"), add("DIRECTION('',(0.,0.,1.))"), add("DIRECTION('',(1.,0.,0.))")
    return f"AXIS2_PLACEMENT_3D('',#{at},#{z},#{x})"


def shells(add):
    for _ in range(150_000):
        add(f"TACTILE_SHELL('',#{shell})")


def frames(add):
    # 30,000 parts nothing uses, each of the cube's shape, which lists 20,000 frames at the origin.
    for _ in range(30_000):
        part = add(f"PRODUCT_DEFINITION('design','',#{form},#{dc})")
        add(f"SHAPE_DEFINITION_REPRESENTATION(#{add(f"PRODUCT_DEFINITION_SHAPE('','',#{part})")},#{rep})")
    origin = frame(add)
    all = [add(origin) for _ in range(20_000)]
    return re.sub(rf"^(#{rep} = ADVANCED_BREP_SHAPE_REPRESENTATION\('[^']*',\()", lambda m: m.group(1) + ",".join(f"#{one}" for one in all) + ",", body, flags=re.M)


def aspects(add):
    ctx = re.search(rf"^#{rep} = .*,#(\d+)\)", body, re.M).group(1)
    origin = frame(add)
    items = [add(origin) for _ in range(20_000)]
    held = add("SHAPE_REPRESENTATION('',(" + ",".join(f"#{one}" for one in items) + f"),#{ctx})")
    for _ in range(20_000):
        aspect = add(f"SHAPE_ASPECT('','',#{of},.T.)")
        add(f"SHAPE_DEFINITION_REPRESENTATION(#{add(f"PROPERTY_DEFINITION('','',#{aspect})")},#{held})")


write("shells.stp", shells)
write("frames.stp", frames)
write("aspects.stp", aspects)
