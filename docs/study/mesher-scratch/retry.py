"""What's left unmeshed when a shape a way refused is tried again with its closed faces cut in two.
   python3 -I retry.py QUALITY.jsonl SPLIT.jsonl"""
import json, sys
load = lambda p: [json.loads(l) for l in open(p)]
q, s = load(sys.argv[1]), load(sys.argv[2])
for way in ("gmsh", "netgen"):
    cut = {r["shape"] for r in s if r["variant"] == way + " split" and r["outcome"] == "meshed"}
    for v in dict.fromkeys(r["variant"] for r in q if r["variant"].startswith(way)):
        rows = [r for r in q if r["variant"] == v]
        no = [r["shape"] for r in rows if r["outcome"] != "meshed"]
        print(v, "| tried", len(rows), "| meshed", len(rows) - len(no), "| after the retry", len(rows) - len([x for x in no if x not in cut]), "| left:", [x for x in no if x not in cut])
