"""The platform's inexact math that CalculiX calls as it solves (third_party/calculix/README.md).

`python3 math_calls.py CCX [DECK...]`, on Linux alone, solves each deck, or measure.py's generated
studies without one, under math_calls.c, which notes every call of a sine, a power, a logarithm,
and their like, and the routine it came from. It fails on a call KNOWN doesn't have: that solve's
answer could be one platform's own, and nothing here has compared it with another's.

CCX has its symbols. Linked with Silico's libm shim, it calls nothing but complex functions here.
"""

import collections
import os
import re
import shutil
import subprocess
import sys
import tempfile

from fea import environment, run

HERE = os.path.dirname(os.path.abspath(__file__))
IMPORTS = os.path.join(HERE, "..", "..", "third_party", "occt", "scripts", "check-math-imports.sh")
# Calls that change no number of a result: each has one argument whatever's solved, on which the
# platforms agree, or goes into the results file's headings.
KNOWN = {
    "log10 from frdheader": "how many digits a heading's time takes",
    "atan from frd": "pi, for a heading",
    "atan from arpack": "pi, for the least and greatest frequency asked for",
    "pow from dsaup2_": "the machine's epsilon to the 2/3, under which an eigenvalue counts as 0",
    "pow from dsconv_": "the same",
    "pow from dseupd_": "the same",
}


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


def main():
    if not sys.platform.startswith("linux"):
        sys.exit("math_calls.py: Linux alone, whose loader puts one library ahead of another")
    ccx, decks = shutil.which(sys.argv[1]) or os.path.abspath(sys.argv[1]), sys.argv[2:]
    if decks:
        named = [(path, open(path).read()) for path in decks]
    else:
        from measure import generated

        named = [(name, asking_movements(deck) if "*STATIC" in deck else deck) for name, _, deck in generated()]
    good, runs, total = True, collections.Counter(), collections.defaultdict(collections.Counter)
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
                print(f"{name}: calls {call}, {calls[call]} times, which nothing has compared between platforms")
    for kind, calls in sorted(total.items()):
        print(f"{runs[kind]} {kind} studies call", ", ".join(f"{call} ({times})" for call, times in sorted(calls.items())) or "no inexact math")
    # Every run writes a heading.
    if "log10" in names("--undefined-only", ccx) and not any(total.values()):
        good = False
        print("not one call was noted, so the library wasn't loaded")
    sys.exit(not good)


if __name__ == "__main__":
    main()
