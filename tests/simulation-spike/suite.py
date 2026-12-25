"""python3 suite.py CCX TESTS OUT: CalculiX's own test decks solved once each, on one thread; a line
of JSON for each, with the cards it has, how it ended, its results' hashes and, on Linux, the
inexact math it called and from where. Its .dat, seven digits of text, is kept in OUT/dat."""
import collections
import concurrent.futures
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "simulation"))
from fea import frd_lines, run
from math_calls import Counted

ccx, tests, out = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), os.path.abspath(sys.argv[3])
os.makedirs(os.path.join(out, "dat"), exist_ok=True)
files = sorted(os.listdir(tests))
short = lambda raw: hashlib.sha256(raw).hexdigest()[:16]
directory = tempfile.mkdtemp()
counted = Counted(ccx, directory) if sys.platform.startswith("linux") else None


def solve(deck):
    name = deck[:-4]
    with open(os.path.join(tests, deck), "rb") as f:
        text = f.read()
    said = text.decode("latin1")
    here = tempfile.mkdtemp(prefix="suite-")
    # Beside the deck, what it reads: files of its own name, and those it names.
    for file in files:
        if not file.endswith(".ref") and (file.startswith(name + ".") or file.lower() in said.lower()):
            shutil.copy(os.path.join(tests, file), here)
    row = {"deck": name, "cards": sorted({re.sub(r"\s+", "", c).upper() for c in re.findall(r"(?m)^\*([A-Za-z][A-Za-z \-]*)", said)})}
    options = re.findall(r"(?im)^\*(STEP|SURFACE BEHAVIOR|CONTACT PAIR|STATIC|DYNAMIC|TIE|PLASTIC|DLOAD|ORIENTATION|TRANSFORM|HYPERELASTIC|MPC|ELEMENT)\b([^\n]*)", said)
    row["options"] = sorted({re.sub(r"\s+", "", a + b).upper()[:80] for a, b in options if not a.upper() == "ELEMENT"} | {"ELEMENT:" + m.upper() for m in re.findall(r"(?i)TYPE\s*=\s*([A-Z0-9]+)", said)})
    if counted:
        ran, calls = counted.run(None, directory=here, name=name, timeout=150)
        row["calls"] = dict(sorted(calls.items()))
    else:
        ran = run(ccx, None, directory=here, name=name, timeout=150)
    row.update(ended=ran.ended(), finished=ran.finished(), seconds=round(ran.seconds, 1))
    for end in (".dat", ".frd"):
        path = os.path.join(here, name + end)
        if os.path.exists(path):
            row[end[1:]] = short(b"".join(frd_lines(path))) if end == ".frd" else short(open(path, "rb").read())
            if end == ".dat" and os.path.getsize(path) < 3e6:
                shutil.copy(path, os.path.join(out, "dat"))
    shutil.rmtree(here)
    return row


with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool, open(os.path.join(out, "suite.jsonl"), "w") as f:
    rows = []
    for row in pool.map(solve, [file for file in files if file.endswith(".inp")]):
        rows.append(row)
        f.write(json.dumps(row) + "\n")
        f.flush()
print(len(rows), "decks:", dict(collections.Counter(row["ended"] for row in rows)))
print("calls:", json.dumps(sum((collections.Counter(dict.fromkeys(row.get("calls", {}), 1)) for row in rows), collections.Counter()).most_common(200)))
