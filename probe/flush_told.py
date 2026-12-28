# Temporary: what the pieces' check said of nearly flush faces, against each one's volume by
# hand and the lines (probe/slant.cpp, `lines`).
#   flush_told.py sweep LOG LINES                    the kernel's own pairs (probe/flush.rs)
#   flush_told.py documents LOG LINES MANIFEST CHECKS  the documents (probe/flush.py; CHECKS:
#                                                    a line of `silico check --json` for each)
#   flush_told.py lines LOG LINES                    booleans with no figure but the lines'
# A result is right where its volume is by hand's to what the fuzzy value could move the faces
# that meet, and no line finds a stretch of it wrong deeper than five fuzzy values.
import collections, json, re, sys

mode = sys.argv[1]


def read(path):
    out = []
    for line in open(path, errors="replace"):
        line = line[2:] if line.startswith("L {") else line
        try:
            out.append(json.loads(re.sub(r"(?<=[:,\[])-?(nan|inf)\b", "null", line)))
        except ValueError:
            print("unreadable:", line[:160].rstrip())
    return out


lines = {r["flag"]: r for r in read(sys.argv[3])}
cases = []  # (what, family, the boolean, by hand or None, whether it was refused)
if mode in ("sweep", "lines"):
    last = None
    for r in read(sys.argv[2]):
        if "op" in r:
            last = r
            if mode == "lines":
                cases.append((re.sub(r"\s+", " ", r["by"])[-60:], "-", r, None, False))
        elif "threw" in r:
            print("threw:", json.dumps(r)[:300])
            last = None
        elif "want" in r and last is not None:
            cases.append(("%s %s x%s" % (r["tool"], r["does"], r["scale"]), r["tool"], last, r, "refused" in r))
            last = None
else:
    manifest = json.load(open(sys.argv[4]))
    made = collections.defaultdict(list)
    for r in read(sys.argv[2]):
        name = re.search(r"/([^/ ]+)\.silico", r.get("of", ""))
        if name and "op" in r:
            made[name[1]].append(r)
        else:
            print("threw or unknown:", json.dumps(r)[:300])
    problems, said = {}, collections.defaultdict(list)
    for r in read(sys.argv[5]):
        name = re.search(r"([^/]+)\.silico$", r["file"])[1]
        problems[name] = {p["feature"] for p in r["problems"]}
        if "error" in r:
            said[(manifest[name]["family"], "error", r["error"]["code"])].append((name, r["error"]["message"]))
        for p in r["problems"]:
            said[(manifest[name]["family"], p["feature"], p["code"])].append((name, p["message"]))
    print(len(problems), "of", len(manifest), "documents checked,", sum(not v for v in problems.values()), "with no problem")
    for k, each in sorted(said.items(), key=str):
        print("  refused:", len(each), *k, "e.g.", *each[0])
    unmade = collections.Counter()
    for name, m in manifest.items():
        if name not in problems:
            continue
        left = list(made.get(name, []))
        for want in m["made"]:
            r = next((r for r in left if r["op"] == want["op"]), None)
            if r is None:
                unmade[(m["family"], want["feature"])] += 1
                continue
            left.remove(r)
            cases.append(("%s %s" % (name, want["feature"]), m["family"] + " " + m["places"], r,
                          dict(want, want=want["volume"]), want["feature"] in problems[name]))
        if left:
            print("more booleans than the manifest has:", name, len(left))
    print("booleans no document got to:", dict(unmade))


def band(r, told):
    if told is None:
        return "?"
    x = abs(told["gap"]) / r["f"]
    return "0" if x < 1e-6 else "to 0.5" if x <= 0.5 else "to 1" if x <= 1 else "to 1.25" if x <= 1.25 else "to 2" if x <= 2 else "to 5" if x <= 5 else "past 5"


boxes, bands, wider, shown = collections.Counter(), collections.Counter(), collections.defaultdict(collections.Counter), []
worst = collections.defaultdict(float)
for what, family, r, told, refused in cases:
    l = lines.get(r.get("flag"))
    if r["skipped"].strip():
        boxes[("skipped",)] += 1
        continue
    flagged = "flagged" if r["wrong"] else "passed"
    if refused:
        boxes[("refused", flagged)] += 1
        continue
    by_lines = None if l is None or "error" in l else l["deep_bad"] == 0
    by_hand = None
    if told is not None:
        gap = abs(told["gap"])
        off = abs(r["v"] - told["want"])
        by_hand = off <= told["area"] * (min(gap, 4 * r["f"]) + 2 * r["f"]) + 1e-9 * max(r["a"], r["b"])
        if by_hand:
            worst[family] = max(worst[family], off / (told["area"] * r["f"]))
    known = [x for x in (by_lines, by_hand) if x is not None]
    truth = "unjudged" if not known else "right" if all(known) else "wrong"
    split = " (hand and lines differ)" if len(set(known)) > 1 else ""
    boxes[(truth + split, flagged)] += 1
    bands[(band(r, told), truth, flagged)] += 1
    for k in ("1", "2", "4", "10"):
        wider[k][(truth, "flagged" if r["wrong" if k == "1" else "wrong_" + k] else "passed")] += 1
    if flagged == "flagged" or truth != "right" or split:
        shown.append((truth != "right", flagged, what, truth + split, r, told, l))
print("\nTHE COUNT (accepted, and not skipped by the rule)")
for k, n in sorted(boxes.items()):
    print("  ", n, *k)
print("BY HOW FAR APART, in fuzzy values")
for k, n in sorted(bands.items()):
    print("  ", n, *k)
print("WITH A WIDER BOUNDARY, that many times")
for k, c in wider.items():
    print("  ", k, dict(("%s and %s" % x, n) for x, n in sorted(c.items())))
print("the right ones' most, in fuzzy values over the faces that meet:", {k: float("%.2g" % v) for k, v in sorted(worst.items())})
for _, flagged, what, truth, r, told, l in sorted(shown, key=lambda x: (x[0], x[1], x[2])):
    print("CASE", flagged, truth, "|", what, "|", r["op"], "v %.10g" % r["v"],
          "" if told is None else "want %.10g off %.3g gap %.4g = %.4g f" % (told["want"], r["v"] - told["want"], told["gap"], told["gap"] / r["f"]),
          "f %.4g" % r["f"], "wrong %d of %d" % (r["wrong"], r["pieces"]), "wider", [r.get("wrong_" + k) for k in ("2", "4", "10")],
          "deep/f", ["%.3g" % (x / r["f"]) for x in r.get("deep", [])[:6]], "tol", r.get("tol"), "valid" if r["valid"] else "INVALID",
          "lines", None if l is None else {k: l.get(k) for k in ("bad", "deep_bad", "deep", "most", "lost", "error") if k in l})
