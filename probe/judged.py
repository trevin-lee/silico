# Temporary: which booleans to judge by lines, and what the lines and the pieces' check said.
#   judged.py which LOG           the flags to judge: each accepted one the rule checks, and
#                                 each flagged one it skips
#   judged.py passed LOG          those it didn't flag, whose files can go
#   judged.py flags LOG...        those it flagged that the rule checks, to keep
#   judged.py sample N LOG...     of the flagged ones it skips, up to N of each kind, from as
#                                 many files as there are
#   judged.py told LINES LOG...   the two side by side (LINES: `slant lines`' output)
import collections, json, os, re, sys


def rows(path):
    # Each boolean the check logged, with what the harness said of it, if it's the harness's.
    out = []
    for line in open(path, errors="replace"):
        try:
            r = json.loads(line)
        except ValueError:
            continue
        if "part" in r:
            if out and "told" not in out[-1] and "does" in r:
                out[-1]["told"] = r
        elif "op" in r:
            r["file"] = os.path.basename(path)[: -len(".jsonl")]
            out.append(r)
    return out


def why(r):
    return " ".join(sorted(set(r["skipped"].split())))


def refused(r):
    return "refused" in r.get("told", {})


def kind(r):
    empty = abs(r["v"]) <= 1e-9 * max(abs(r["a"]), abs(r["b"]))
    return (why(r), r["op"], "kept" if r["kept_wrong"] else "left out",
            "refused" if refused(r) else "empty" if empty else "built")


mode = sys.argv[1]
if mode == "which":
    for r in rows(sys.argv[2]):
        if "flag" in r and not refused(r) and (r["wrong"] or not why(r)):
            print(r["flag"])
elif mode == "passed":
    for r in rows(sys.argv[2]):
        if "flag" in r and not r["wrong"]:
            print(r["flag"])
elif mode == "flags":
    for path in sys.argv[2:]:
        for r in rows(path):
            if r["wrong"] and not why(r):
                print(r["flag"])
elif mode == "sample":
    kinds = collections.defaultdict(lambda: collections.defaultdict(list))
    for path in sys.argv[3:]:
        for r in rows(path):
            if r["wrong"] and why(r):
                kinds[kind(r)][r["file"]].append(r["flag"])
    for k, files in sorted(kinds.items()):
        print(sum(map(len, files.values())), "of", k, "in", len(files), "files", file=sys.stderr)
        # The middle one of each file, the files spread over those there are.
        names = sorted(files)
        n = min(int(sys.argv[2]), len(names))
        for i in range(n):
            flags = files[names[i * len(names) // n]]
            print(flags[len(flags) // 2])
else:
    lines = {}
    for line in open(sys.argv[2], errors="replace"):
        if line.startswith("L {"):
            try:
                r = json.loads(re.sub(r"\b-?(nan|inf)\b", "null", line[2:]))
                lines[r["flag"]] = r
            except ValueError:
                print("unreadable:", line[:200])
    total = collections.Counter()
    most = []
    for path in sys.argv[3:]:
        for r in rows(path):
            l = lines.get(r.get("flag"))
            rule = "skipped (%s)" % why(r) if why(r) else "checked"
            said = "flagged" if r["wrong"] else "passed"
            took = "refused" if refused(r) else "invalid" if not r["valid"] else "taken"
            if l is None:
                by = "not judged"
            elif l.get("error"):
                by = "lines failed"
            else:
                by = "right" if l["bad"] == 0 else "WRONG"
                if l["bad"] == 0 and not why(r):
                    most.append(l["most"])
            total[(rule, took, said, by)] += 1
            if by in ("WRONG", "lines failed") or (r["wrong"] and l):
                print(r["file"], rule, took, said, by, json.dumps({k: r[k] for k in ("op", "pieces", "wrong", "kept_wrong", "loose", "unsure", "v", "a", "b", "f")}),
                      json.dumps(r.get("told", {}).get("tool", r.get("by", "")[-160:])), json.dumps({k: v for k, v in (l or {}).items() if k not in ("op",)}))
    for k, n in sorted(total.items()):
        print("TOLD", n, *k, sep=" | ")
    most.sort()
    if most:
        print("the checked and right: the longest stretch of a line the two disagree on, median %.3g, 90th %.3g, most %.3g mm"
              % tuple(most[min(len(most) - 1, int(q * len(most)))] for q in (0.5, 0.9, 1)))
