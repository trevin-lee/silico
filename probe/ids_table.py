# Temporary (probe/sketch-edit-ids): what sketch_ids' records say, by kind of edit.
import json
import sys
from collections import Counter, defaultdict

rows = [json.loads(line) for line in open(sys.argv[1])]
failed = [r for r in rows if "failed" in r]
rows = [r for r in rows if "failed" not in r]
print("records", len(rows), "failed", len(failed), Counter(r["failed"][:120] for r in failed).most_common(5))


def differ(answers):
    n = sum(answers.values())
    return 1 - sum((v / n) ** 2 for v in answers.values()) if n else 0.0


kinds = defaultdict(list)
for r in rows:
    if not r["name"].startswith("hand"):
        kinds[r["kind"]].append(r)
print("kind: edits tried, reached the solve, answer turns on the IDs (of those; chance two tries differ), the same file tried again differs, named otherwise only, made two ways")
for kind, list_ in sorted(kinds.items()) + [("all", [r for l in kinds.values() for r in l])]:
    judged = [r for r in list_ if any(a == "made" or a.startswith("refused") for a in r["answers"])]
    varied = [r for r in judged if len(r["answers"]) > 1]
    again = [r for r in judged if len(r["again"]) > 1]
    names = [r for r in judged if len(r["answers"]) == 1 and len(r["names"]) > 1]
    shapes = [r for r in judged if r["shapes"] > 1]
    n = max(1, len(judged))
    print(f"{kind}: {len(list_)}, {len(judged)}, {len(varied)} ({100 * len(varied) / n:.1f}%; {100 * sum(differ(r['answers']) for r in judged) / n:.1f}%), {len(again)}, {len(names)}, {len(shapes)}")
for r in rows:
    if r["name"].startswith("hand"):
        print("HAND", r["name"], r["op"][:90], r["answers"], "again", r["again"], json.dumps(r["numbers"][:1]))
