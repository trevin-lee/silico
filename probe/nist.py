# Temporary: NIST's real parts worked on at each setting (probe/real_parts.rs).
#   nist.py parts DIR      one solid of each part, not its other files of the same shape
#   nist.py differ OUT     the flags whose settings disagree, and a tenth of the rest
#   nist.py told OUT       right, wrong, or refused, at each setting
import collections, glob, json, os, re, sys

what, where = sys.argv[1], sys.argv[2]
if what == "parts":
    by = {}
    for path in sorted(glob.glob(where + "/*.brep")):
        name = os.path.basename(path)
        part = re.match(r"nist_(ctc|ftc)_(\d+)", name)
        # One of part 2's takes longer than any run allows.
        if part and "tg" not in name and "ctc_02_asme1_ap203" not in name:
            # The smallest file of each.
            k = part[0]
            if k not in by or os.path.getsize(path) < os.path.getsize(by[k]):
                by[k] = path
    print("\n".join(by[k] for k in sorted(by)))
    sys.exit()


def row(line):
    return json.loads(re.sub(r"(?<=[:,\[])-?(nan|inf)\b", "null", line))


modes = [m for m in ("today", "none", "nm2", "nm5", "nm10", "nm20") if os.path.isdir(os.path.join(where, m))]
rows = collections.defaultdict(dict)
for mode in modes:
    for path in sorted(glob.glob("%s/%s/*.jsonl" % (where, mode))):
        last = None
        for line in open(path, errors="replace"):
            try:
                r = row(line)
            except ValueError:
                continue
            if "op" in r:
                last = r
            elif "does" in r:
                rows[(r["part"], r["tool"], r["does"])][mode] = dict(r, log=last)
                last = None


def volume(r):
    return r["log"]["v"] if r and r.get("log") else None


def agree(by):
    v = [volume(by.get(m)) for m in modes]
    if any(x is None for x in v):
        return all(x is None for x in v)
    size = max(by[modes[0]]["log"]["a"], 1e-9)
    return max(v) - min(v) <= 2e-7 * size and len({r.get("ok") for r in by.values()}) == 1


if what == "differ":
    for n, (k, by) in enumerate(sorted(rows.items())):
        if not agree(by) or n % 10 == 0:
            for m in modes:
                if by.get(m, {}).get("log") and by[m]["log"].get("flag"):
                    print(by[m]["log"]["flag"])
    sys.exit()

lines = {}
for line in open(where + "/lines.txt", errors="replace"):
    try:
        r = row(line[2:])
        lines[r["flag"]] = r
    except ValueError:
        pass
count, shown = collections.defaultdict(collections.Counter), []
for k, by in sorted(rows.items()):
    same = agree(by)
    said = []
    for m in modes:
        r = by.get(m)
        log = (r or {}).get("log") or {}
        l = lines.get(log.get("flag"))
        judged = "unasked" if l is None else "unsure" if "error" in l else "right" if l["deep_bad"] == 0 else "WRONG"
        end = "missing" if r is None else "refused" if "refused" in r else "accepted"
        count[m][(end, judged)] += 1
        said.append("%s %s %s %.10g" % (m, end, judged, volume(r) or 0))
    if not same or any("WRONG" in s for s in said):
        shown.append("%s: %s" % (" ".join(k), "; ".join(said)))
print(len(rows), "booleans,", sum(not agree(by) for by in rows.values()), "on which the settings disagree")
for m in modes:
    print(m, dict(sorted((" ".join(k), v) for k, v in count[m].items())))
print("\n".join(shown))
