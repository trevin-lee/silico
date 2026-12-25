"""CalculiX's own test decks, solved once each on one thread (docs/study/simulation-solver.md, section 2).

`python3 suite.py CCX TESTS OUT`: TESTS is the `test` directory of CalculiX's source archive
(third_party/calculix/VERSION), which the build leaves out. A line of JSON for each deck goes to
OUT: the cards it has, how it ended, its results' hashes, and, on Linux, the platform's inexact math
it called and from where. A few minutes. It tells and doesn't judge: some of the decks are meant to
fail.
`python3 suite.py compare LINUX OTHER`: two such files laid side by side, the decks whose solve calls
no inexact math apart from those that do. It fails if one of the first differs.

Before a study of a new kind is offered, the decks with its cards say whether it has given the
same bytes on every platform.
"""

import collections
import concurrent.futures
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile

from fea import frd_lines, run
from math_calls import ESTIMATE, KNOWN, Counted


def solve(ccx, counted, tests, files, deck):
    name = deck[: -len(".inp")]
    with open(os.path.join(tests, deck), encoding="latin1") as f:
        text = f.read()
    here = tempfile.mkdtemp(prefix="suite-")
    # Beside the deck, what it reads: files of its own name, and those it names.
    for file in files:
        if not file.endswith(".ref") and (file.startswith(name + ".") or file.lower() in text.lower()):
            shutil.copy(os.path.join(tests, file), here)
    row = {"deck": name, "cards": sorted({re.sub(r"\s+", "", card).upper() for card in re.findall(r"(?m)^\*([A-Za-z][A-Za-z \-]*)", text)})}
    if counted:
        ran, calls = counted.run(None, directory=here, name=name, timeout=150)
        row["calls"] = dict(sorted(calls.items()))
    else:
        ran = run(ccx, None, directory=here, name=name, timeout=150)
    row.update(ended=ran.ended(), finished=ran.finished(), seconds=round(ran.seconds, 1))
    for ending in ("dat", "frd"):
        path = os.path.join(here, f"{name}.{ending}")
        if os.path.exists(path):
            with open(path, "rb") as f:
                raw = b"".join(frd_lines(path)) if ending == "frd" else f.read()
            row[ending] = hashlib.sha256(raw).hexdigest()[:16]
    shutil.rmtree(here)
    return row


def compare(linux, other):
    a, b = ({row["deck"]: row for row in map(json.loads, open(path))} for path in (linux, other))
    how = lambda rows, deck: [rows.get(deck, {}).get(what) for what in ("ended", "finished")]
    ended = sorted(deck for deck in a.keys() | b.keys() if how(a, deck) != how(b, deck))
    alike = [deck for deck in sorted(a) if deck not in ended]
    done = [deck for deck in alike if how(a, deck) == ["exit 0", True]]
    left = [deck for deck in alike if how(a, deck) == ["exit 0", False]]
    print(f"{len(a)} decks, {len(ended)} of which ended otherwise on the other: {' '.join(ended)}")
    print(f"{len(left)} ended with exit 0 on both and never said they finished: {' '.join(left)}")
    apart = 0
    for calls, decks in (
        ("no inexact math", [deck for deck in done if not set(a[deck]["calls"]) - set(KNOWN) - ESTIMATE]),
        ("some", [deck for deck in done if set(a[deck]["calls"]) - set(KNOWN) - ESTIMATE]),
    ):
        differ = [deck for deck in decks if any(a[deck].get(ending) != b[deck].get(ending) for ending in ("dat", "frd"))]
        print(f"{len(decks)} whose solve calls {calls}, {len(differ)} of which differ: {' '.join(differ)}")
        apart += len(differ) if calls != "some" else 0
    return not ended and not apart


def main():
    if sys.argv[1] == "compare":
        sys.exit(not compare(*sys.argv[2:]))
    ccx, tests, out = (os.path.abspath(path) for path in sys.argv[1:])
    files = sorted(os.listdir(tests))
    decks = [file for file in files if file.endswith(".inp")]
    ended = collections.Counter()
    with tempfile.TemporaryDirectory() as directory, concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool, open(out, "w") as f:
        counted = Counted(ccx, directory) if sys.platform.startswith("linux") else None
        for row in pool.map(lambda deck: solve(ccx, counted, tests, files, deck), decks):
            f.write(json.dumps(row) + "\n")
            ended[row["ended"]] += 1
    print(f"{len(decks)} decks:", dict(ended))


if __name__ == "__main__":
    main()
