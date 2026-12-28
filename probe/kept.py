# Temporary: where the kernel kept each boolean of the documents, a line each:
#   python3 -I kept.py LOG MANIFEST > NAME FEATURE OP DIR WANT AREA GAP/F VOLUME
import collections, json, re, sys

made = collections.defaultdict(list)
for line in open(sys.argv[1], errors="replace"):
    r = json.loads(re.sub(r"(?<=[:,\[])-?(nan|inf)\b", "null", line))
    name = re.search(r"/([^/ ]+)\.silico", r.get("of", ""))
    if name and "op" in r:
        made[name[1]].append(r)
for name, m in json.load(open(sys.argv[2])).items():
    left = made[name]
    for want in m["made"]:
        r = next((r for r in left if r["op"] == want["op"]), None)
        if r is None:
            print("never made:", name, want["feature"], file=sys.stderr)
            continue
        left.remove(r)
        print(name, want["feature"], r["op"], "/tmp/silico-flags/" + r["flag"], repr(want["volume"]), repr(want["area"]),
              "%.3f" % (want["gap"] / r["f"]), repr(r["v"]))
