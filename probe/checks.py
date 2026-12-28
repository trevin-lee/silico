# Temporary: what the pieces' check said of every boolean a suite made.
#   python3 -I checks.py LOG
import collections, json, re, sys

rows, bad = [], 0
for line in open(sys.argv[1], errors="replace"):
    try:
        rows.append(json.loads(line))
    except ValueError:
        bad += 1


def test(r):
    # The test's name: this process's (in-process kernels) or the one that started the worker.
    for words in (r.get("by", ""), r.get("of", "")):
        m = re.search(r"--exact (\S+)", words)
        if m:
            return m[1]
    return (r.get("of", "") or r.get("by", ""))[-120:].strip()


ran = [r for r in rows if "pieces" in r]
print(len(rows), "booleans,", bad, "unreadable,", sum("skipped" in r for r in rows), "of several tools (not checked),",
      sum("threw" in r for r in rows), "threw")
t, u = sum(r["t"] for r in ran if "t" in r), sum(r["t_pieces"] for r in ran)
print("the booleans took %.1f s, their checks %.2f s (%.2f%%); pieces %d, asked %d, unsure %d" % (
    t, u, 100 * u / max(t, 1e-9), sum(r["pieces"] for r in ran), sum(r["asked"] for r in ran), sum(r["unsure"] for r in ran)))
for r in sorted(ran, key=lambda r: -r["t_pieces"])[:12]:
    print("  slowest: check %.4f s, boolean %.4f s, pieces %d, asked %d, %s" % (r["t_pieces"], r.get("t", 0), r["pieces"], r["asked"], test(r)))
wrong = [r for r in ran if r["wrong"]]
print(len(wrong), "wrong by their pieces;", sum(isinstance(r.get("again"), dict) and r["again"]["wrong"] == 0 and r["again"]["valid"] for r in wrong), "right again with no fuzzy value")
by = collections.defaultdict(list)
for r in wrong:
    by[test(r)].append(r)
for name, rs in sorted(by.items()):
    print("==", name, len(rs))
    for r in rs[:6]:
        print("  ", json.dumps({k: v for k, v in r.items() if k not in ("by", "of", "t", "t_pieces")}))
