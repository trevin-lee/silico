# Temporary (docs/study/simulation-mesher.md's spike): the same meshes from two platforms.
#   python compare.py LINUX_RESULTS MACOS_RESULTS
import json, os, sys

import numpy as np

A, B = sys.argv[1:3]


def read_mesh(path):
    with open(path, "rb") as f:
        data = f.read()
    nn, nt, nb = np.frombuffer(data, "<i8", 3, 8)
    return np.frombuffer(data, "<f8", nn * 3, 32).reshape(-1, 3), data[8:32] + data[32 + int(nn) * 24:], (int(nn), int(nt), int(nb)), data


print("| mesh | Linux nodes/tets/tris | macOS | same bytes | same links | nodes that differ | most a node moved, mm |\n|---|---|---|---|---|---|---|")
if os.path.isdir(f"{A}/meshes") and os.path.isdir(f"{B}/meshes"):
    for name in sorted(set(os.listdir(f"{A}/meshes")) | set(os.listdir(f"{B}/meshes"))):
        try:
            (xa, la, ca, da), (xb, lb, cb, db) = read_mesh(f"{A}/meshes/{name}"), read_mesh(f"{B}/meshes/{name}")
        except FileNotFoundError as e:
            print(f"| {name} | missing: {e.filename} |")
            continue
        gap = differ = "-"
        if len(xa) == len(xb):
            d = np.linalg.norm(xa - xb, axis=1)
            gap, differ = f"{d.max():.3g}", int((d > 0).sum())
        print(f"| {name[:-5]} | {'/'.join(map(str, ca))} | {'/'.join(map(str, cb))} | {da == db} | {la == lb} | {differ} | {gap} |")

for exp, key in (("quality", ("variant", "shape")), ("handover_mesh", ("mesher", "build", "via", "shape"))):
    rows = []
    for d in (A, B):
        path = f"{d}/{exp}.jsonl"
        rows.append({tuple(r[k] for k in key): r for r in map(json.loads, open(path))} if os.path.exists(path) else {})
    if not (rows[0] and rows[1]):
        continue
    groups = {}
    for k in rows[0]:
        if k in rows[1]:
            g = groups.setdefault(k[:-1], [0, 0, 0, 0, []])
            a, b = rows[0][k], rows[1][k]
            g[0] += 1
            g[1] += a["outcome"] == b["outcome"]
            both = a["outcome"] == b["outcome"] == "meshed"
            g[2] += both
            g[3] += both and a["sha"] == b["sha"]
            if both and a["sha"] != b["sha"]:
                g[4].append(k[-1])
    print(f"\n{exp}: | what | shapes | same outcome | meshed on both | byte for byte the same | not |\n|---|---|---|---|---|---|")
    for g, (n, o, m, s, no) in groups.items():
        print(f"| {' '.join(g)} | {n} | {o} | {m} | {s} | {', '.join(no[:12])} |")
