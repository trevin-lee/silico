"""Runs the spike's cases, each in a process of its own: run.py <binary> <results> <seeds>.

Writes what each printed (its poses in hex), how it ended, and, in <results>.log, how long it
took and whether three runs agreed byte for byte."""

import collections
import subprocess
import sys
import time

binary, results, seeds = sys.argv[1], sys.argv[2], int(sys.argv[3])


def run(args):
    start = time.monotonic()
    try:
        p = subprocess.run([binary, *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60)
        code, text, err = p.returncode, p.stdout.decode(errors="replace"), p.stderr.decode(errors="replace")
    except subprocess.TimeoutExpired:
        code, text, err = "timeout", "", ""
    return code, text, err, time.monotonic() - start


names = run(["list"])[1].split()
log = open(results + ".log", "w")
with open(results, "w") as out:
    for name in names:
        runs = [run([name]) for _ in range(3)]
        same = len({(r[0], r[1]) for r in runs}) == 1
        code, text, err, took = runs[0]
        out.write(f"### {name} exit {code}\n{text}")
        log.write(f"{name}: exit {code}, {'same' if same else 'DIFFERENT'} in three runs, {took:.2f} s{' ' + err.strip()[:300] if code else ''}\n")
    kinds, odd = collections.Counter(), []
    different = 0
    slowest = []
    for seed in range(seeds):
        code, text, err, took = run(["random", str(seed)])
        if seed % 5 == 0 and run(["random", str(seed)])[:2] != (code, text):
            different += 1
        first = text.split("\n")[0]
        family = "solvable" if seed % 2 == 0 else "arbitrary"
        family += " near" if seed % 4 < 2 else " far"
        kind = ("HANG" if code == 124 or code == "timeout" else f"CRASH {code}" if code else
                "HOLDS" if "HOLDS" in first else "WRONG" if "RETURNED-WRONG" in first else "THREW")
        kinds[(family, kind)] += 1
        out.write(f"### random {seed} exit {code}\n{text}")
        slowest.append((took, seed))
        if kind in ("HANG",) or kind.startswith("CRASH") or (family.startswith("solvable near") and kind != "HOLDS"):
            odd.append(f"{seed} {kind} {first} {err.strip()[:200]}")
    log.write(f"random: {different} of {(seeds + 4) // 5} seeds differed when run again\n")
    for (family, kind), n in sorted(kinds.items()):
        log.write(f"random {family}: {kind} {n}\n")
    log.write("random slowest: " + ", ".join(f"{t:.2f} s seed {s}" for t, s in sorted(slowest)[-5:]) + "\n")
    log.write("\n".join(odd[:60]) + "\n")
log.close()
print(open(results + ".log").read())
