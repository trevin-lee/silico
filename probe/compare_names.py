# Temporary: what differs between one setting's names and another's.
#   python3 -I compare_names.py TODAY/names.jsonl THEN/names.jsonl
import json, sys

one, two = ({r["document"]: r for r in map(json.loads, open(f))} for f in sys.argv[1:3])


# An element's numbers, in order: where it is, and its measures.
def numbers(v):
    if isinstance(v, bool) or v is None or isinstance(v, str):
        return []
    if isinstance(v, (int, float)):
        return [float(v)]
    return [n for q in (v.values() if isinstance(v, dict) else v) for n in numbers(q)]


def elsewhere(p, q):
    p, q = numbers(p), numbers(q)
    return len(p) != len(q) or any(abs(x - y) > 1e-3 * max(1.0, 1e-3 * abs(x)) for x, y in zip(p, q))


kept = moved = 0
for name in sorted(one):
    a, b = one[name], two.get(name)
    if b is None:
        print(name, "isn't there")
        continue
    if bool(a.get("elements")) != bool(b.get("elements")):
        print(name, "elements", len(a.get("elements") or []), "then", len(b.get("elements") or []), json.dumps(b.get("why") or b.get("refused"))[:300])
        continue
    x, y = ({(e.get("feature"), e.get("name")): e for e in r.get("elements") or []} for r in (a, b))
    gone, new = sorted(set(x) - set(y), key=str), sorted(set(y) - set(x), key=str)
    other = sorted((k for k in set(x) & set(y) if elsewhere(x[k], y[k])), key=str)
    kept += len(set(x) & set(y))
    moved += len(other)
    if gone or new or other:
        print(name, "names gone %d, new %d, on another place or size %d:" % (len(gone), len(new), len(other)), [k[1] for k in (gone + new + other)][:4])
print(len(one), "documents,", kept, "names kept,", moved, "of them elsewhere")
