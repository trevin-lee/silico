# Temporary: what slant.cpp's cases say, by kind and fuzzy value.
import json, sys
rows = []
for name in sys.argv[1:]:
    for line in open(name):
        try:
            rows.append(json.loads(line))
        except ValueError:
            print("UNREADABLE", line[:200])
print(len(rows), "cases")
MODES = {"0": "none", "s": "Silico's", "t": "shared box", "d": "a tenth"}


def rel(r, op, m):
    x = r.get(op + "_" + m)
    return None if x is None or "error" in x else abs(x["rel"])


kinds = sorted({r["tag"].split(":")[0] for r in rows})
for kind in kinds:
    S = [r for r in rows if r["tag"].split(":")[0] == kind]
    print("\n==", kind, len(S))
    for op in ("cut", "common"):
        for m in MODES:
            T = [r for r in S if op + "_" + m in r]
            if not T:
                continue
            e = [rel(r, op, m) for r in T]
            bad = {lim: sum(x is not None and x > lim for x in e) for lim in (0.1, 1e-2, 1e-3, 1e-4, 1e-5, 1e-6)}
            x = [r[op + "_" + m] for r in T]
            wrong = [q for q in x if "error" not in q and abs(q["rel"]) > 1e-3]
            right = [q for q in x if "error" not in q and abs(q["rel"]) <= 1e-3]
            print(op, MODES[m], "n", len(T), "errors", sum(q is None for q in e), "off by more than", bad,
                  "| of those off by 1e-3: valid", sum(q["valid"] for q in wrong), "warned", sum(bool(q["warn"]) for q in wrong),
                  "caught by a point a face", sum(q["points_wrong"] > 0 for q in wrong), "by every piece", sum(q.get("pieces_wrong", 0) > 0 for q in wrong),
                  "by area", sum(max(q.get("area_a", 0), q.get("area_b", 0)) > 1e-3 * abs(q["v"]) ** (2 / 3) for q in wrong),
                  "| of the right: warned", sum(bool(q["warn"]) for q in right), "points wrong", sum(q["points_wrong"] > 0 for q in right), "pieces wrong", sum(q.get("pieces_wrong", 0) > 0 for q in right),
                  "area off", sum(max(q.get("area_a", 0), q.get("area_b", 0)) > 1e-3 * max(abs(q["v"]), 1e-9) ** (2 / 3) for q in right),
                  "| seconds: boolean %.1f measure %.1f points %.2f area %.1f pieces %.2f" % tuple(sum(q.get(k, 0) for q in x if "error" not in q) for k in ("t", "t_measure", "t_points", "t_area", "t_whole")))
print("\n== every case off by more than 1e-3 at any fuzzy value")
for r in rows:
    ms = [m for m in MODES if "cut_" + m in r]
    if any((rel(r, op, m) is None or rel(r, op, m) > 1e-3) for op in ("cut", "common") for m in ms):
        def s(q):
            return "ERR" if "error" in q else "%.6f%s%s%s" % (q["rel"] + 1, "" if q["valid"] else "!", "w" if q["warn"] else "", "p%d/%d q%d/%d" % (q["points_wrong"], q["points"], q.get("pieces_wrong", -1), q.get("pieces", -1)))
        print(r["tag"], r["case"], "f %.3g" % r.get("f", 0), *("%s cut %s common %s;" % (MODES[m], s(r["cut_" + m]), s(r["common_" + m])) for m in ms))
print("\n== right results whose pieces are said to be wrong")
for r in rows:
    for m in MODES:
        for op in ("cut", "common"):
            q = r.get(op + "_" + m)
            if q and "error" not in q and abs(q["rel"]) <= 1e-3 and q.get("pieces_wrong"):
                print(r["tag"], r["case"], MODES[m], op, q["rel"], q["pieces_wrong"], q["pieces"])
print("\n== the bug's part, changed")
for r in rows:
    if r["tag"].startswith("bug"):
        print(r["tag"], r["case"], *("%s %s" % (MODES[m], "%.6f" % (rel(r, "common", m)) if rel(r, "common", m) is not None else "ERR") for m in MODES if "cut_" + m in r))
