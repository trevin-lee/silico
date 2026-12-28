"""Runs CalculiX on every case in cases.py and compares what it finds with the answer by hand.

`python3 check.py CCX [THREADS [FOUND]]` prints a row for each value and exits 1 if one is further
from its answer than its case allows. An error that should shrink as the mesh is refined is given
for every mesh, coarsest first. FOUND is a file the values are written to, a line each, with
every digit CalculiX gives, to lay beside values.txt.
"""

import os
import shutil
import sys

from cases import cases
from fea import run


def main():
    ccx = shutil.which(sys.argv[1]) or os.path.abspath(sys.argv[1])
    threads = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    wrong, found = 0, []
    print(f"{'case':28} {'mesh':8} {'nodes':>7} {'what':46} {'found':>13} {'by hand':>13} {'error':>10} {'seconds':>8}")
    for name, size, deck, read in cases():
        ran = run(ccx, deck, threads=threads, timeout=900)
        nodes = deck[: deck.index("*ELEMENT")].count("\n") - 1
        if ran.code != 0 or not ran.finished():
            print(f"{name:28} {size:8} {nodes:7} {ran.ended()}: {ran.said.strip().splitlines()[-1:]}")
            wrong += 1
            continue
        # A card ccx can't read is skipped with a warning and nothing else.
        for line in sorted({line.strip() for line in ran.said.splitlines() if "*WARNING" in line}):
            print(f"{name:28} {size:8} {nodes:7} {line}  WRONG", flush=True)
            wrong += 1
        for what, value, answer, allowed in read(ran):
            # Of an answer of 0, the miss itself.
            error = (value - answer) / abs(answer or 1)
            bad = not abs(error) <= allowed
            wrong += bad
            found.append(f"{name}, {size}: {what}: {value:.9g}\n")
            print(f"{name:28} {size:8} {nodes:7} {what:46} {value:13.6g} {answer:13.6g} {error:+10.2%} {ran.seconds:8.2f}{'  WRONG' if bad else ''}", flush=True)
        shutil.rmtree(ran.directory)
    if len(sys.argv) > 3:
        with open(sys.argv[3], "w") as f:
            f.writelines(found)
    print(f"{wrong} wrong" if wrong else "every value within its case's allowance")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
