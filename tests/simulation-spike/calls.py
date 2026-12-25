"""python3 calls.py COUNTS STUDIES BINARY: which math functions each kind of study called, from where."""
import collections
import json
import subprocess
import sys

kinds = [json.loads(line)["study"].split()[0] for line in open(sys.argv[2])]
rows = [json.loads(line) for line in open(sys.argv[1])]
print(len(kinds), "studies,", len(rows), "counted")
if len(kinds) != len(rows):
    sys.exit(1)
names = {}
def name(at):
    if at not in names:
        # The call is the instruction before the one it returns to.
        said = subprocess.run(["addr2line", "-f", "-e", sys.argv[3], hex(int(at, 16) - 1)], capture_output=True, text=True).stdout
        names[at] = (said.split() or ["?"])[0]
    return names[at]
for kind in sorted(set(kinds)):
    total, runs = collections.Counter(), 0
    for of, row in zip(kinds, rows):
        if of == kind:
            runs += 1
            for key, times in row.items():
                function, at = key.split()
                total[f"{function} from {name(at)}"] += times
    print(kind, runs, "runs:", json.dumps(total.most_common()))
