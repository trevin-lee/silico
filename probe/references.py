# Temporary: which entries of a determinism reference a setting moves, and in what.
#   python3 -I references.py REFERENCE NOW
import collections, json, sys


def read(path):
    try:
        return json.load(open(path))
    except (OSError, ValueError) as e:
        sys.exit("unread: %s" % e)


a, b = read(sys.argv[1]), read(sys.argv[2])
while isinstance(a, dict) and len(a) == 1:
    k = next(iter(a))
    a, b = a[k], b.get(k, {})
moved, keys = [], collections.Counter()
for name in a:
    if a[name] != b.get(name):
        which = sorted(k for k in a[name] if a[name][k] != (b.get(name) or {}).get(k)) if isinstance(a[name], dict) else ["all"]
        moved.append((name, which))
        keys.update(which)
print(len(a), "entries,", len(moved), "moved,", len(set(b) - set(a)), "new; in", dict(keys))
for name, which in moved:
    print("  ", name, " ".join(which))
