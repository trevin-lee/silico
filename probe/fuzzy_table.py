# Temporary: every boolean of the yardstick at each setting of the fuzzy value: right, wrong,
# or refused, and what changed from today's setting.
#   python3 -I fuzzy_table.py OUT [all] > table        (OUT/MODE/... as the workflow writes them)
# A volume is right within what today's fuzzy value could move the faces that meet, whatever
# the setting (the yardstick never moves), and a document's result only where no line through
# it finds a stretch wrong deeper than five fuzzy values. "Refused" is Silico's own word: the
# kernel's (an empty or invalid result, OCCT's error), or a feature's (a fuse of two solids or
# one that adds nothing, a cut or a common that removes nothing); of those, what OCCT gave is judged too.
import collections, json, os, re, sys

out = sys.argv[1]
MODES = {"today": "f, as today", "none": "none (1e-7)", "nm2": "2 nm", "nm5": "5 nm", "nm10": "10 nm", "nm20": "20 nm", "half": "half f", "twice": "twice f", "box": "f on the exact box"}
# Those a line calls wrong and none of its four neighbours a hair away does: the line's own
# error (it grazes a seam), taken for right where the volume is, and counted at the end.
ONE_LINE = set()


def read(path):
    rows = []
    if not os.path.exists(path):
        print("no", path)
        return rows
    for line in open(path, errors="replace"):
        line = line[2:] if line.startswith("L {") else line
        try:
            rows.append(json.loads(re.sub(r"(?<=[:,\[])-?(nan|inf)\b", "null", line)))
        except ValueError:
            print("unreadable:", path, line[:120].rstrip())
    return rows


def off_by(gap, area, f, a, b):
    return area * (min(abs(gap), 4 * f) + 2 * f) + 1e-9 * max(a, b)


# By set, by the boolean's own key: (how it ended, whether OCCT's volume is right, a note).
def documents(mode, which, first):
    base = os.path.join(out, mode, which)
    manifest = json.load(open(os.path.join(out, which + "-manifest.json")))
    lines = {r["flag"]: r for r in read(base + ".lines")}
    made, problems = collections.defaultdict(list), {}
    for r in read(base + ".jsonl"):
        name = re.search(r"/([^/ ]+)\.silico", r.get("of", ""))
        if name and "op" in r:
            made[name[1]].append(r)
        else:
            print("threw or unknown:", mode, json.dumps(r)[:200])
    for r in read(base + "-checks.jsonl"):
        problems[re.search(r"([^/]+)\.silico$", r["file"])[1]] = {p["feature"]: p for p in r["problems"]}
    said = {}
    for name, m in manifest.items():
        if name not in problems:
            for want in m["made"]:
                said[(name, want["feature"])] = ("unchecked", None, "")
            continue
        left = made[name]
        for want in m["made"]:
            key = (name, want["feature"])
            r = next((r for r in left if r["op"] == want["op"]), None)
            p = problems[name].get(want["feature"])
            if r is None:
                said[key] = ("never made", None, p["message"][:90] if p else "")
                continue
            left.remove(r)
            f = first.setdefault(key, r["f"])
            room = want["room"] if "room" in want else off_by(want["gap"], want["area"], f, r["a"], r["b"])
            by_hand = abs(r["v"] - want["volume"]) <= room
            l = lines.get(r.get("flag"))
            by_lines = l is None or "error" in l or l["deep_bad"] == 0
            if by_lines and l and l.get("alone"):
                ONE_LINE.add((which, mode) + key)
            broken = r.get("tol_r", 0) > 100 * f
            note = "v %.10g want %.10g, %s solids, valid %s, tolerance %.3g, gap %.3g f" % (
                r["v"], want["volume"], r.get("solids"), r["valid"], r.get("tol_r", 0), want["gap"] / f)
            if not by_lines:
                note += ", lines differ %s of %s (volume %s)" % (l["deep_bad"], l["lines"], "right" if by_hand else "wrong")
            if broken:
                note += ", BROKEN by its tolerance"
            right = by_hand and by_lines
            said[key] = ("refused" if p else "right" if right else "wrong", right, note + (" | " + p["message"][:120] if p else ""))
    return said


def kernels(path, key_of, gap_of):
    said, seen = {}, collections.Counter()
    for r in read(path):
        k = key_of(r)
        seen[k] += 1
        k = k + (seen[k],)
        f, want, a, b = r["f"], r["want"], r["base"], r["tool_volume"]
        room = off_by(gap_of(r), r["area"], f, a, b)
        if "refused" in r:
            # An empty result or an invalid one: right only where there's nothing to have.
            said[k] = ("refused", want <= room, "%s, want %.8g" % (r["refused"], want))
            continue
        right = r["ok"] and abs(r["volume"] - want) <= room
        op = r["does"]
        guard = r["solids"] != 1 or op in ("Cut", "Common") and r["volume"] >= a * (1 - 1e-9) or op == "Fuse" and r["volume"] <= a * (1 + 1e-9)
        said[k] = ("refused" if guard else "right" if right else "wrong", right,
                   "v %.10g want %.10g, %d solids, valid %s, gap %.3g f" % (r["volume"], want, r["solids"], r["ok"], gap_of(r) / f))
    return said


def nearest(r):
    # The least two level faces of a pair of boxes are apart, but not as one.
    d = [abs(p - q) for i in range(3) for p in (0, r["a"][i]) for q in (r["o"][i], r["o"][i] + r["b"][i])]
    d = [x for x in d if x > 1e-12]
    return min(d + [1.0])


sets = collections.defaultdict(dict)
SETS = {"documents": "documents", "ten": "the ten and their exact siblings", "fresh": "fresh documents", "ordinary": "ordinary parts"}
first_of = collections.defaultdict(dict)
for mode in MODES:
    if not os.path.isdir(os.path.join(out, mode)):
        continue
    for which, name in SETS.items():
        if os.path.exists(os.path.join(out, mode, which + ".jsonl")):
            sets[name][mode] = documents(mode, which, first_of[which])
    if os.path.exists(os.path.join(out, mode, "fine.jsonl")):
        sets["pairs by the nanometre"][mode] = kernels(os.path.join(out, mode, "fine.jsonl"), lambda r: (r["tool"], r["scale"], r["gap"], r["does"]), lambda r: r["gap"])
    if not os.path.exists(os.path.join(out, mode, "pairs.jsonl")):
        continue
    sets["pairs"][mode] = kernels(os.path.join(out, mode, "pairs.jsonl"), lambda r: (r["tool"], r["scale"], r["gap"], r["does"]), lambda r: r["gap"])
    sets["hostile boxes"][mode] = kernels(os.path.join(out, mode, "boxes.jsonl"), lambda r: (r["part"], str(r["a"]), str(r["b"]), str(r["o"]), r["does"]), nearest)

for what, by_mode in sets.items():
    print("\n==", what)
    print("%-22s %7s %7s %8s   %s" % ("", "right", "wrong", "refused", "of the refused, OCCT's own answer was"))
    today = by_mode.get("today", {})
    for mode, said in by_mode.items():
        c = collections.Counter(x[0] for x in said.values())
        r = collections.Counter({True: "right", False: "wrong"}[x[1]] for x in said.values() if x[0] == "refused")
        more = ", ".join("%d %s" % (n, k) for k, n in sorted(c.items()) if k not in ("right", "wrong", "refused"))
        print("%-22s %7d %7d %8d   %d right, %d wrong%s" % (MODES[mode], c["right"], c["wrong"], c["refused"], r["right"], r["wrong"], "; " + more if more else ""))
    for mode, said in by_mode.items():
        if mode == "today":
            continue
        moved = collections.Counter()
        shown = collections.defaultdict(list)
        full = lambda x: x[0] if x[0] != "refused" else "refused, " + ("right" if x[1] else "wrong")
        for k in today:
            now = said.get(k, ("missing", None, ""))
            if full(today[k]) != full(now):
                moved[(full(today[k]), full(now))] += 1
                shown[(full(today[k]), full(now))].append((k, now[2], today[k][2]))
        print("from today to", MODES[mode] + ":", "; ".join("%d %s -> %s" % ((n,) + k) for k, n in sorted(moved.items())) or "nothing changed")
        for k, each in sorted(shown.items()):
            for key, now, was in each[: 400 if len(sys.argv) > 2 else 6]:
                print("    %s -> %s: %s: %s [today: %s]" % (k + (" ".join(map(str, key)), now[:230], was[:150])))

# Of documents, those with a boolean OCCT gets wrong, accepted or refused; those that stop
# building something they build today; and those mended.
manifests = {name: json.load(open(os.path.join(out, which + "-manifest.json"))) for which, name in SETS.items() if name in sets}
print("\n== by document")
for name, m in manifests.items():
    by_mode, today = sets[name], sets[name].get("today", {})
    for mode, said in by_mode.items():
        accepted, refused = {k[0] for k, x in said.items() if x[0] == "wrong"}, {k[0] for k, x in said.items() if x[0] == "refused" and not x[1]}
        lost = {k[0] for k, x in today.items() if x[0] == "right" and said[k][0] != "right"}
        lost_wrong = {k[0] for k, x in today.items() if x[0] == "right" and (said[k][0] == "wrong" or said[k][0] == "refused" and not said[k][1])}
        bad = {k[0] for k, x in today.items() if x[0] == "wrong" or x[0] == "refused" and not x[1]}
        still = accepted | refused
        by = collections.Counter(m[d]["places"] for d in accepted), collections.Counter(m[d]["places"] for d in refused - accepted), collections.Counter(m[d]["places"] for d in lost)
        print("%-34s %-20s of %4d: wrong and accepted %3d %s, wrong and refused %3d %s; no longer build %3d %s (%d of them wrong), mended %d" % (
            name, MODES[mode], len(m), len(accepted), dict(by[0]), len(refused - accepted), dict(by[1]), len(lost), dict(by[2]), len(lost_wrong), len(bad - still)))
        for d in sorted(accepted):
            print("      accepted wrong at %s: %s" % (MODES[mode], d))

print("\n== one line's error, taken for right:", len(ONE_LINE))
for x in sorted(ONE_LINE):
    print("   ", *x)

print("\n== the ten, at each setting")
for key in sorted(sets.get("the ten and their exact siblings", {}).get("today", {})):
    print(" ".join(key))
    for mode, said in sets["the ten and their exact siblings"].items():
        x = said.get(key, ("missing", None, ""))
        print("    %-20s %-10s %s" % (MODES[mode], x[0], x[2][:260]))
