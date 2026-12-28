# Temporary: how wide the joints of the documents' booleans are (probe/joints.cpp, `gaps`).
#   python3 -I joints_table.py OUT > joints.txt
# Every pair of faces, one of each of two solids of a boolean, that lie on one another within a
# micrometre: by how the document holds its numbers, by family, by the part's size, and by how
# many times a rounded length is repeated. In nanometres.
import collections, json, os, re, sys

out = sys.argv[1]
EDGES = (0.001, 0.1, 0.5, 1, 2, 5, 10, 20, 50, 100, 200, 500, 1000)
rows = []
for which in ("documents", "ten", "fresh", "ordinary"):
    if not all(map(os.path.exists, ("%s/%s.gaps" % (out, which), "%s/today/%s.jsonl" % (out, which)))):
        print("no", which)
        continue
    manifest = json.load(open("%s/%s-manifest.json" % (out, which)))
    of = {}
    for line in open("%s/today/%s.jsonl" % (out, which), errors="replace"):
        try:
            r = json.loads(re.sub(r"(?<=[:,\[])-?(nan|inf)\b", "null", line))
        except ValueError:
            continue
        name = re.search(r"/([^/ ]+)\.silico", r.get("of", ""))
        if name and "flag" in r:
            of[r["flag"]] = name[1], r["op"]
    lost = 0
    for line in open("%s/%s.gaps" % (out, which), errors="replace"):
        g = json.loads(line[2:])
        if "error" in g or g["flag"] not in of:
            lost += 1
            continue
        name, op = of[g["flag"]]
        m = manifest[name]
        rows.append(dict(set=which, name=name, op=op, family=m["family"], places=m["places"], size=m["size"], pick=m.get("pick", {}), **g))
    print(which, "booleans measured", sum(r["set"] == which for r in rows), "not", lost)


def spread(widths):
    # How many fall up to each edge.
    c, low = [], -1
    for e in EDGES:
        c.append(sum(low < w <= e for w in widths))
        low = e
    return " ".join("%6d" % n for n in c)


def head(what):
    print("\n== %s\n%-34s %6s" % (what, "", "joints") + " " + " ".join("%6s" % ("<=%g" % e) for e in EDGES) + "   widest")


def show(name, rs, pick=lambda r: r["wide"]):
    w = [1e6 * x for r in rs for x in pick(r)]
    if w:
        far = max(rs, key=lambda r: max(pick(r), default=-1))
        print("%-34s %6d %s   %.3g nm, %s (%g mm)" % (name, len(w), spread(w), max(w), far["name"], far["size"]))


flat = lambda r: [x for x in r["wide"]] if not any("bspline" in k for k in r["kinds"]) else []
curved = lambda r: [v for k, v in r["kinds"].items() if "bspline" in k]
head("by how the numbers are held (each boolean's 24 widest joints; helix and swept walls apart)")
for places in ("full", "6", "4", "3", "share", "whole", "tenth", "hundredth", "inch"):
    show(places, [r for r in rows if r["places"] == places], flat)
head("a helix's, a sweep's, or a loft's wall (a B-spline) on another face: OCCT's own fit, and rounding")
for family in sorted({r["family"] for r in rows}):
    show(family + ", full or 6", [r for r in rows if r["family"] == family and r["places"] not in ("3", "4")], curved)
    show(family + ", 3 or 4", [r for r in rows if r["family"] == family and r["places"] in ("3", "4")], curved)
head("Silico's rounding alone (numbers in full, or to 6 decimals), by family")
ours = [r for r in rows if r["places"] in ("6", "full")]
for which, family in sorted({(r["set"], r["family"]) for r in ours}):
    show(which + " " + family, [r for r in ours if r["family"] == family and r["set"] == which], flat)
head("Silico's rounding alone, by the part's size (mm)")
for low, high in ((0, 5), (5, 20), (20, 50), (50, 200), (200, 500), (500, 2000)):
    show("%g to %g" % (low, high), [r for r in ours if low <= r["size"] < high], flat)
head("a spacing's repeats (racks, whole nanometres each), by how many teeth")
for count in sorted({r["pick"]["count"] for r in ours if r["family"] == "rack"}):
    show(str(count), [r for r in ours if r["family"] == "rack" and r["pick"]["count"] == count], flat)
head("pads one on another (towers, tilted or not), by how many")
for deep in range(2, 11):
    show(str(deep), [r for r in ours if r["family"] in ("tower", "leaning") and len(r["pick"]["shares"]) == deep], flat)
head("typed to 4 decimals, by family")
typed = [r for r in rows if r["places"] == "4"]
for which, family in sorted({(r["set"], r["family"]) for r in typed}):
    show(which + " " + family, [r for r in typed if r["family"] == family and r["set"] == which], flat)

print("\n== joints inside each value's bad band, 1.0 to 1.7 times it, of joints wider than 0.001 nm")
for name, rs in (("numbers in full or to 6 decimals", ours), ("typed to 4 decimals", typed), ("typed to 3", [r for r in rows if r["places"] == "3"]),
                 ("ordinary parts", [r for r in rows if r["set"] == "ordinary"])):
    for how, pick in (("flat and round", flat), ("helix, sweep, loft", curved)):
        w = [1e6 * x for r in rs for x in pick(r) if 1e6 * x > 0.001]
        said = "; ".join("%g nm: %d in, %d past" % (v, sum(v <= x <= 1.7 * v for x in w), sum(x > 1.7 * v for x in w)) for v in (2, 5, 10, 20))
        print("%-34s %-18s of %5d: %s" % (name, how, len(w), said))
