# Temporary: what slant_cases.rs's logs say, by how the tube's made and where the rod's seam is.
import collections, json, sys

T = collections.defaultdict(collections.Counter)
missed, bores = [], collections.Counter()
t = u = 0
for name in sys.argv[1:]:
    last = None
    for line in open(name):
        try:
            r = json.loads(line)
        except ValueError:
            T["unreadable"][line[:60]] += 1
            continue
        if "pieces" in r or "threw" in r:
            if last is not None and "pieces" in last:
                bores["wrong" if last["wrong"] else "right"] += 1
            last = r
            t += r.get("t", 0)
            u += r.get("t_pieces", 0)
            continue
        if "case" not in r:
            T["other"][json.dumps(r)[:80]] += 1
            continue
        c, last = last or {}, None
        key = (r["tag"].split("-")[0], r["made"], "seam %g" % r["rodseam"])
        seen = "caught" if c.get("wrong") else "missed"
        if r.get("refused"):
            T[key]["refused by the kernel, " + seen] += 1
        elif abs(r["rel"]) <= 1e-3 and r["valid"]:
            T[key]["right, called wrong" if c.get("wrong") else "right"] += 1
        else:
            kind = "unchanged (a feature refuses it)" if abs(r["left"]) < 1e-6 else "ACCEPTED WRONG"
            T[key][kind + ", " + seen] += 1
            if c.get("wrong"):
                a = c.get("again")
                fixed = isinstance(a, dict) and a["wrong"] == 0 and a["valid"]
                T[key]["   of the caught, right again with no fuzzy value by its pieces" if fixed else "   of the caught, wrong both ways"] += 1
            elif kind == "ACCEPTED WRONG":
                missed.append((r, {k: v for k, v in c.items() if k not in ("by", "of")}))
for k, c in sorted(T.items(), key=str):
    print(k, sum(v for n, v in c.items() if not n.startswith(" ")), dict(c))
print("bores and rods before the last:", dict(bores))
print("booleans %.0f s, checks %.1f s" % (t, u))
print(len(missed), "accepted, wrong, and missed")
for m in missed[:20]:
    print(json.dumps(m))
