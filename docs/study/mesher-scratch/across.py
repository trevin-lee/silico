"""Which shapes two platforms mesh to different bytes.
   python3 -I across.py LINUX.jsonl MAC.jsonl   (quality.jsonl or everywhere.jsonl)"""
import json, sys
def load(p):
    return {(r["variant"], r["shape"]): r for r in map(json.loads, open(p)) if not r.get("times") and not r.get("swap")}
a, b = load(sys.argv[1]), load(sys.argv[2])
nodes = lambda r: (r.get("made") or {}).get("nodes")
for v in dict.fromkeys(k[0] for k in a):
    both = [k for k in a if k[0] == v and k in b]
    meshed = [k for k in both if a[k]["outcome"] == b[k]["outcome"] == "meshed"]
    same = [k for k in meshed if (a[k].get("sha"), a[k].get("sha_edges")) == (b[k].get("sha"), b[k].get("sha_edges"))]
    print(f"{v}: on both {len(both)}, meshed on both {len(meshed)}, same bytes {len(same)}")
    for k in sorted(set(meshed) - set(same)): print("   differs:", k[1], nodes(a[k]), nodes(b[k]), "edges only" if a[k].get("sha") == b[k].get("sha") else "")
    for k in both:
        if a[k]["outcome"] != b[k]["outcome"]: print("   ends differ:", k[1], a[k]["outcome"], b[k]["outcome"])
