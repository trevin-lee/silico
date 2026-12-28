# Temporary: what the pieces' check said of ordinary parts, a log for each document or test.
#   python3 -I ordinary.py TREE LOG...
# With the ruling's rule applied (a boolean it skips is counted apart), and each flag put to
# the feature whose stored fingerprint has the result's volume.
import collections, glob, json, os, re, sys

tree = sys.argv[1]
total = collections.Counter()
times = []


def rows(path):
    out = []
    for line in open(path, errors="replace"):
        try:
            out.append(json.loads(line))
        except ValueError:
            total["unreadable"] += 1
    return out


def features(stem):
    # Every "id", with the volume of the fingerprint that follows it, in the document `stem`.
    names = {}
    for path in glob.glob(tree + "/**/" + stem + ".silico", recursive=True):
        if "/target/" in path or "/.pixi/" in path:
            continue
        last = None
        for line in open(path):
            m = re.search(r'^\s*"id": "([a-z][0-9a-z]*)"|\{"id": "([a-z][0-9a-z]*)", "type"', line)
            if m:
                last = m[1] or m[2]
            m = re.search(r'"fingerprint": \{"volume": ([-0-9.e]+)', line)
            if m and last:
                names.setdefault(float(m[1]), last)
    return names


for path in sys.argv[2:]:
    stem = os.path.basename(path)[: -len(".jsonl")]
    known = features(stem)
    each = collections.Counter()
    last = None
    for r in rows(path):
        if "part" in r:
            if last is not None and last.get("wrong"):
                print("   ", stem, "that was", json.dumps(r))
            if r.get("unmade"):
                each["unmade"] += 1
            if "refused" in r:
                each["refused"] += 1
            last = None
            continue
        if "threw" in r:
            each["threw"] += 1
            print("   ", stem, "threw", r["threw"])
            continue
        last = r
        each["booleans"] += 1
        why = " ".join(sorted(set(r["skipped"].split())))
        took = r["t_rule"] + (0 if why else r["t_pieces"])
        times.append((took, r["t"], stem, r["op"], r["pieces"], why, r["t_pieces"]))
        if why:
            each["skipped: " + why] += 1
        else:
            each["checked"] += 1
            each["pieces"] += r["pieces"]
            each["asked"] += r["asked"]
            each["unsure"] += r["unsure"]
        if r["wrong"]:
            each["flagged" if not why else "flagged, but skipped"] += 1
            near = [n for v, n in known.items() if abs(v - r["v"]) <= 1e-6 * max(1.0, abs(v))]
            print("   ", stem, "FLAG" if not why else "flag skipped (%s)" % why, "feature", near or "?",
                  json.dumps({k: v for k, v in r.items() if k not in ("by", "of", "skipped", "t_rule")}))
    total.update(each)
    print("==", stem, dict(each))
print("ALL", dict(total))
t, u = sum(x[1] for x in times), sum(x[0] for x in times)
print("the booleans took %.2f s, the check as ruled %.2f s: %.1f%%" % (t, u, 100 * u / max(t, 1e-9)))
print("the check without the rule %.2f s" % sum(x[6] for x in times))
ran = [x for x in times if not x[5]]
print("of the %d checked: booleans %.2f s, checks %.2f s" % (len(ran), sum(x[1] for x in ran), sum(x[0] for x in ran)))
shares = sorted(x[0] / max(x[1], 1e-9) for x in ran)
if shares:
    print("each one's share: median %.1f%%, 90th %.1f%%, most %.1f%%" % tuple(100 * shares[min(len(shares) - 1, int(q * len(shares)))] for q in (0.5, 0.9, 1)))
for x in sorted(times, reverse=True)[:10]:
    print("  most added: %.4f s to a boolean of %.4f s, %s %s, %d pieces, skipped: %s" % (*x[:5], x[5] or "no"))
