"""The platform's inexact math that CalculiX calls as it solves (docs/design/simulation.md, section 15).

`python3 math_calls.py CCX [DECK...]` solves each deck, or without one measure.py's generated
studies and the decks Silico writes (tests/golden/simulation), under math_calls.c, which notes
every call of a sine, a power, a logarithm, and their like, and the routine it came from. It fails
on a call KNOWN doesn't have. A solve that calls none can't differ between two platforms by their
math libraries, and that, not two machines agreeing, is why CalculiX may use them.

The calls are counted on Linux alone, whose loader puts one library ahead of another; CCX has its
symbols. On every platform it holds the library's two constants a solve takes to their values.
"""

import collections
import glob
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile

from fea import environment, run
from measure import generated

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..")
IMPORTS = os.path.join(ROOT, "third_party", "occt", "scripts", "check-math-imports.sh")
DECKS = os.path.join(ROOT, "tests", "golden", "simulation", "*", "job.inp")
# The calls a study may make. An entry has one argument whatever is solved, and its value worked by
# hand and held on every platform (CONSTANTS), or it shapes a heading's text alone. A call whose
# argument changes with the study is never one, however little it seems to decide: glibc picks its
# code for these functions by the processor, so machines that agreed say nothing of the next.
# They're told apart here by routine and not by argument, so read these places again when VERSION
# or a patch changes: each is where its routine calls that function.
KNOWN = {
    "log10 from frdheader": "a heading: how many digits its time takes (frdheader.c, 125 and 126)",
    "atan from frd": "a heading: pi, for a time given in it (frd.c, 107)",
    "atan from arpack": "atan(1), pi's quarter (arpack.c, 180)",
    "pow from dsaup2_": "ARPACK's limit on what counts as 0 (dsaup2.f, 273)",
    "pow from dsconv_": "the same (dsconv.f, 112)",
    "pow from dseupd_": "the same (dseupd.f, 431)",
}
# Each the double nearest the true value, which lies above it by 0.276 of a unit in the last place
# and by 0.230: a library gives another only if it errs by over 0.72 of one. ARPACK's exponent is
# the double nearest 2/3, not 2/3.
CONSTANTS = {
    "atan(1)": (math.atan, (1.0,), "0x1.921fb54442d18p-1"),
    "2^-53 to the power 2/3": (math.pow, (2.0**-53, 2.0 / 3.0), "0x1.965fea53d6e46p-36"),
}
# What ccx's estimate of its stresses' error calls, which a deck that asks for stresses gets.
ESTIMATE = {"cos from calceigenvalues_", "atan2 from calceigenvalues_"}


def library(directory):
    """math_calls.c as a library to load ahead of libm."""
    path = os.path.join(directory, "math_calls.so")
    subprocess.run([os.environ.get("CC", "cc"), "-O1", "-fno-builtin", "-shared", "-fPIC", "-o", path, os.path.join(HERE, "math_calls.c"), "-ldl", "-lpthread"], check=True)
    return path


def names(which, path):
    """The functions a library defines (`--defined-only`), or a program asks others for (`--undefined-only`)."""
    said = subprocess.run(["nm", "-D", which, path], check=True, capture_output=True, text=True).stdout
    return {line.split()[-1].split("@")[0] for line in said.splitlines() if line.strip()}


class Counted:
    """Runs of one program with its calls noted."""

    def __init__(self, ccx, directory):
        self.ccx, self.directory, self.library, self.names = ccx, directory, library(directory), {}

    def run(self, deck, **more):
        """The run, and how often each function was called from each routine."""
        with tempfile.NamedTemporaryFile(dir=self.directory) as calls:
            ran = run(self.ccx, deck, env=environment(1, LD_PRELOAD=self.library, MATH_CALLS=calls.name), **more)
            rows = [line.split() for line in open(calls.name).read().splitlines()]
        total = collections.Counter()
        for function, place, times in rows:
            total[f"{function} from {self.routine(place)}"] += int(times)
        return ran, total

    def routine(self, place):
        if place not in self.names:
            # A call is the instruction before the one it returns to.
            asked = ["addr2line", "-f", "-e", self.ccx, hex(int(place, 16) - 1)]
            self.names[place] = subprocess.run(asked, check=True, capture_output=True, text=True).stdout.split()[0]
        return self.names[place]


def asking_movements(deck):
    """The deck with its results asked for as Silico's decks ask: every node's movement, no more."""
    text, asked = re.subn(r"(?m)^\*(NODE FILE|EL FILE|NODE OUTPUT|ELEMENT OUTPUT|NODE PRINT|EL PRINT)[^\n]*\n([^*\n][^\n]*\n)*", "", deck)
    assert asked, "the deck asks for no results"
    return text.replace("*END STEP", "*NODE OUTPUT, DOUBLE\nU\n*END STEP")


def constants_hold():
    """Whether this platform's library gives the two constants. Python calls the same one."""
    held = True
    for what, (function, arguments, value) in CONSTANTS.items():
        found = function(*arguments).hex()
        print(f"{what} is {found} here" + ("" if found == value else f", and by hand {value}"))
        held &= found == value
    return held


def studies():
    """(name, deck): measure.py's, and every deck Silico is known to write."""
    for name, _, deck in generated():
        yield name, asking_movements(deck) if "*STATIC" in deck else deck
    for path in sorted(glob.glob(DECKS)):
        yield os.path.relpath(path, ROOT), open(path).read()


def main():
    good = constants_hold()
    if not sys.platform.startswith("linux"):
        print("a solve's calls are counted on Linux alone")
        sys.exit(not good)
    ccx, decks = shutil.which(sys.argv[1]) or os.path.abspath(sys.argv[1]), sys.argv[2:]
    named = [(path, open(path).read()) for path in decks] or list(studies())
    runs, total = collections.Counter(), collections.defaultdict(collections.Counter)
    with tempfile.TemporaryDirectory() as directory:
        counted = Counted(ccx, directory)
        # Every inexact function it could call is one the library notes, or its call would go unseen.
        # fegetround computes nothing: it reads how the processor rounds.
        known = names("--defined-only", counted.library) | {"fegetround"}
        subprocess.run(["bash", IMPORTS, "--allow", " ".join(sorted(known)), ccx], check=True)
        for name, deck in named:
            ran, calls = counted.run(deck, timeout=1500)
            shutil.rmtree(ran.directory)
            kind = "frequency" if "*FREQUENCY" in deck else "static"
            runs[kind] += 1
            total[kind] += calls
            if not ran.sound():
                good = False
                print(f"{name}: {ran.ended()}, and it didn't end as a sound solve does")
            for call in sorted(set(calls) - set(KNOWN)):
                good = False
                print(f"{name}: calls {call}, {calls[call]} times, which isn't known to be alike on every platform")
        # And a call is seen when there is one: a deck that asks for stresses has their error
        # estimated, with cosines.
        asked = next(deck for _, _, deck in generated() if "*STATIC" in deck)
        ran, calls = counted.run(asked, timeout=1500)
        shutil.rmtree(ran.directory)
        if not ESTIMATE <= set(calls):
            good = False
            print(f"a deck that asks for stresses calls {dict(calls)}, and not its error estimate's: calls go unseen")
    for kind, calls in sorted(total.items()):
        print(f"{runs[kind]} {kind} studies call", ", ".join(f"{call} ({times})" for call, times in sorted(calls.items())) or "no inexact math")
    sys.exit(not good)


if __name__ == "__main__":
    main()
