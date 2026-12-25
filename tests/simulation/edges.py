"""Decks and circumstances CalculiX should fail on, and what it does instead: its exit status,
what it says, and the files it leaves. `python3 edges.py CCX [THREADS]` prints a row for each:
it tells and doesn't judge. With SMALL_DISK set to a directory on a file system of some 16 MB, it
fills that disk too, and says so where it's left out.

Each deck is a 10 mm steel cube, held at its foot and pulled at its top, with one thing wrong.
"""

import json
import math
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

from fea import Deck, Mesh, balance, environment, least_jacobian, read_frd, run

HELD = ["*BOUNDARY", "FOOT, 1, 3"]
PULL = ["*CLOAD", "TOP, 3, 250."]


def cube(kind="C3D8", cells=(1, 1, 1), material=None, section=None, held=HELD, load=PULL, step=None, extra=()):
    mesh = Mesh(cells, lambda u, v, w: (10 * u, 10 * v, 10 * w), kind)
    deck = Deck(mesh).nodes("FOOT", mesh.plane(2, 0)).nodes("TOP", mesh.plane(2, 1))
    deck.add(*(material or ["*MATERIAL, NAME=M", "*ELASTIC", "210000., 0.3"]))
    deck.add(*(["*SOLID SECTION, ELSET=EALL, MATERIAL=M"] if section is None else section))
    deck.add(*held, *extra, "*STEP", *(step or ["*STATIC"]), *load, "*NODE FILE", "U, RF", "*EL FILE", "S", "*END STEP")
    return deck.text()


def two_cubes():
    """The cube, and another beside it that nothing holds."""
    other = [
        "*NODE, NSET=NALL", *(f"{100 + n}, {30 + x}., {y}., {z}." for n, (x, y, z) in enumerate(
            [(0, 0, 0), (10, 0, 0), (10, 10, 0), (0, 10, 0), (0, 0, 10), (10, 0, 10), (10, 10, 10), (0, 10, 10)], 1)),
        "*ELEMENT, TYPE=C3D8, ELSET=EALL", "100, 101, 102, 103, 104, 105, 106, 107, 108",
    ]
    whole = cube(load=["*CLOAD", "TOP, 3, 250.", "105, 1, 1."])
    return whole.replace("*NSET, NSET=FOOT", "\n".join(other) + "\n*NSET, NSET=FOOT", 1)


def swap(text, old, new):
    if old not in text:
        raise ValueError(f"no {old!r} in the deck")
    return text.replace(old, new, 1)


def turned_inside_out(kind, whole=True):
    """The cube's first element with its nodes in the other hand's order; `whole` False swaps
    a C3D10's two corners and not their midnodes, which folds it through itself."""
    lines = cube(kind).split("\n")
    at = next(i for i, line in enumerate(lines) if line.startswith("*ELEMENT")) + 1
    fields = lines[at].split(", ")
    if kind == "C3D8":
        fields = [fields[0], *fields[5:9], *fields[1:5]]
    else:
        fields[1], fields[2] = fields[2], fields[1]
        if kind == "C3D10" and whole:
            fields[6], fields[7], fields[8], fields[9] = fields[7], fields[6], fields[9], fields[8]
    lines[at] = ", ".join(fields)
    return "\n".join(lines)


def shaped(deck):
    """The least Jacobian at the nodes of a deck's C3D10s, over a straight one's: what the core
    can work out before a solve, and CalculiX doesn't."""
    points, least, card = {}, [], ""
    for line in deck.splitlines():
        fields = [f.strip() for f in line.split(",") if f.strip()]
        if line.startswith("*"):
            card = line.upper()
        elif card.startswith("*NODE,"):
            points[int(fields[0])] = tuple(map(float, fields[1:4]))
        elif card.startswith("*ELEMENT, TYPE=C3D10"):
            least.append(least_jacobian([points[int(n)] for n in fields[1:]]))
    return round(min(least), 3) if least else None


def decks():
    yield "sound", cube()
    yield "sound, C3D10", cube("C3D10")
    # What holds it.
    yield "nothing held", cube(held=[])
    yield "nothing held, load balanced", cube(held=[], load=["*CLOAD", "TOP, 3, 250.", "FOOT, 3, -250."])
    yield "nothing held, C3D10", cube("C3D10", (2, 2, 2), held=[])
    yield "nothing held, C3D10, 9,261 nodes", cube("C3D10", (10, 10, 10), held=[])
    yield "held in z alone", cube(held=["*BOUNDARY", "FOOT, 3, 3"])
    yield "free to turn", cube(held=["*BOUNDARY", "1, 1, 3"], load=["*CLOAD", "TOP, 1, 250."])
    yield "a second body nothing holds", two_cubes()
    yield "nothing held, scaling", cube(held=[], step=["*STATIC, SOLVER=ITERATIVE SCALING"])
    yield "nothing held, Cholesky", cube(held=[], step=["*STATIC, SOLVER=ITERATIVE CHOLESKY"])
    yield "nothing held, frequency", cube(
        held=[], load=[], material=["*MATERIAL, NAME=M", "*ELASTIC", "210000., 0.3", "*DENSITY", "7.85E-9"],
        cells=(3, 3, 3), step=["*FREQUENCY", "8"])
    # Its mesh.
    yield "inverted C3D8", turned_inside_out("C3D8")
    yield "inverted C3D4", turned_inside_out("C3D4")
    yield "inverted C3D10", turned_inside_out("C3D10")
    yield "C3D10 folded, two corners swapped", turned_inside_out("C3D10", whole=False)
    for off in (4, 8, 20):
        # The midnode of the cube's lowest edge along x, moved up through the elements on it.
        middle = next(line for line in cube("C3D10").split("\n") if line.endswith(", 5, 0, 0"))
        yield f"C3D10 with a midnode {off} mm off", swap(cube("C3D10"), middle, middle.replace(", 5, 0, 0", f", 5, {off}, {off}"))
    yield "two of a brick's nodes in one place", swap(cube(), "2, 0, 0, 10", "2, 0, 0, 0")
    yield "node not defined", swap(cube(), "*ELEMENT, TYPE=C3D8, ELSET=EALL\n1, ", "*ELEMENT, TYPE=C3D8, ELSET=EALL\n1, 9")
    yield "node at NaN", swap(cube(), "2, 0, 0, 10", "2, 0, 0, NaN")
    # Its material.
    yield "section names no material", cube(section=["*SOLID SECTION, ELSET=EALL, MATERIAL=OTHER"])
    yield "no section", cube(section=[])
    yield "material with no stiffness", cube(material=["*MATERIAL, NAME=M", "*DENSITY", "7.85E-9"])
    yield "E = 0", cube(material=["*MATERIAL, NAME=M", "*ELASTIC", "0., 0.3"])
    yield "E < 0", cube(material=["*MATERIAL, NAME=M", "*ELASTIC", "-210000., 0.3"])
    yield "E = NaN", cube(material=["*MATERIAL, NAME=M", "*ELASTIC", "NaN, 0.3"])
    yield "nu = 0.5", cube(material=["*MATERIAL, NAME=M", "*ELASTIC", "210000., 0.5"])
    yield "frequency with no density", cube(step=["*FREQUENCY", "2"], load=[])
    # Its loads.
    yield "no load", cube(load=[])
    yield "NaN load", cube(load=["*CLOAD", "TOP, 3, NaN"])
    yield "infinite load", cube(load=["*CLOAD", "TOP, 3, Infinity"])
    yield "load past a double", cube(load=["*CLOAD", "TOP, 3, 1E400"])
    yield "load of 1e300", cube(load=["*CLOAD", "TOP, 3, 1E300"])
    yield "load on a missing node", cube(load=["*CLOAD", "999, 3, 250."])
    yield "load on a missing set", cube(load=["*CLOAD", "NONE, 3, 250."])
    yield "load is words", cube(load=["*CLOAD", "TOP, 3, heavy"])
    yield "load of 1.234567890123456e-05, 21 characters", cube(load=["*CLOAD", "TOP, 3, 1.234567890123456e-05"])
    yield "load with a decimal comma", cube(load=["*CLOAD", "TOP, 3, 250,5"])
    # Its text.
    yield "card misspelled", swap(cube(), "*CLOAD", "*CLOUD")
    yield "option misspelled", swap(cube(), "*STATIC", "*STATIC, SOLVR=PASTIX")
    yield "solver not built in: PASTIX", swap(cube(), "*STATIC", "*STATIC, SOLVER=PASTIX")
    yield "solver not built in: PARDISO", swap(cube(), "*STATIC", "*STATIC, SOLVER=PARDISO")
    yield "solver of no such name", swap(cube(), "*STATIC", "*STATIC, SOLVER=FASTEST")
    yield "no *END STEP", swap(cube(), "*END STEP\n", "")
    yield "cut off in its nodes", cube()[:60]
    yield "no step", cube().split("*STEP")[0]
    yield "empty", ""
    yield "bytes of noise", bytes((i * 73 + i // 7) % 256 for i in range(4096))
    # Large deflection that can't converge.
    yield "crushed past nothing", cube(
        cells=(2, 2, 2), held=HELD + ["TOP, 1, 2"], step=["*STATIC", "1., 1."], load=["*BOUNDARY", "TOP, 3, 3, -12."]
    ).replace("*STEP", "*STEP, NLGEOM", 1)


def look(ran, deck=None):
    """What a caller can tell from what a run left, and from the deck it was given."""
    row = {"ended": ran.ended(), "said it finished": ran.finished(), "seconds": round(ran.seconds, 3)}
    row["errors"] = [line.strip() for line in ran.said.splitlines() if "*ERROR" in line][:4]
    row["warnings"] = [line.strip() for line in ran.said.splitlines() if "*WARNING" in line][:4]
    row["stderr"] = ran.errors.strip().splitlines()[:4]
    try:
        with open(os.path.join(ran.directory, "spooles.out"), errors="replace") as f:
            row["spooles.out"] = " ".join(f.read().split())[-120:]
    except OSError:
        row["spooles.out"] = None
    row["files"] = ran.files()
    try:
        found, ended = read_frd(ran.path(".frd"))
        values = [v for block in found.values() for node in block.values() for v in node]
        row["frd"] = {
            "reached its end": ended, "results": sorted(found), "values": len(values),
            "not finite": sum(not math.isfinite(v) for v in values),
            "largest displacement": max((abs(v) for node in found.get("DISP", {}).values() for v in node), default=None),
            "largest stress": max((abs(v) for node in found.get("STRESS", {}).values() for v in node), default=None),
            "reaction in z": sum(node[2] for node in found["FORC"].values() if len(node) == 3) if "FORC" in found else None,
            "nodes": {name: len(block) for name, block in found.items()},
        }
    except (OSError, ValueError) as error:
        row["frd"] = f"unreadable: {error}"
        return row
    try:
        row["balance"] = balance(deck, found)
    except (AttributeError, IndexError, KeyError, ValueError, ZeroDivisionError, TypeError):
        row["balance"] = None
    return row


def long_deck():
    """One that takes ccx tens of seconds: about 50,000 nodes."""
    return cube("C3D10", (18, 18, 18))


def show(name, row):
    print(json.dumps({"case": name, **row}), flush=True)


def killed_midway(ccx, threads, sent, after):
    directory = tempfile.mkdtemp(prefix="ccx-")
    with open(os.path.join(directory, "job.inp"), "w") as f:
        f.write(long_deck())
    child = subprocess.Popen([ccx, "-i", "job"], cwd=directory, env=environment(threads), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    time.sleep(after)
    running = child.poll() is None
    asked = time.monotonic()
    child.send_signal(sent)
    said, errors = child.communicate()
    return {
        "was running": running, "returned": child.returncode, "gone after ms": round(1000 * (time.monotonic() - asked), 1),
        "said": said.decode(errors="replace").strip().splitlines()[-3:], "stderr": errors.decode(errors="replace").strip()[-200:],
        "files": {f: os.path.getsize(os.path.join(directory, f)) for f in sorted(os.listdir(directory))},
    }


def outlives_its_parent(ccx, threads, group):
    """Whether ccx runs on once the process that started it is killed: that process alone, or
    with `group`, everything in its process group."""
    directory = tempfile.mkdtemp(prefix="ccx-")
    with open(os.path.join(directory, "job.inp"), "w") as f:
        f.write(long_deck())
    parent = subprocess.Popen(
        [sys.executable, "-c", "import subprocess, sys\nc = subprocess.Popen([sys.argv[1], '-i', 'job'], stdout=subprocess.DEVNULL)\nprint(c.pid, flush=True)\nc.wait()", ccx],
        cwd=directory, env=environment(threads), stdout=subprocess.PIPE, text=True, start_new_session=True,
    )
    child = int(parent.stdout.readline())
    time.sleep(1)
    (os.killpg if group else os.kill)(parent.pid, signal.SIGKILL)
    parent.wait()
    time.sleep(1)
    try:
        os.kill(child, 0)
        alive = True
        os.kill(child, signal.SIGKILL)
    except ProcessLookupError:
        alive = False
    return {"ccx still running a second later": alive}


def said_when(ccx, threads, terminal):
    """When each line of its output reaches a pipe, or a `terminal`, in seconds."""
    directory = tempfile.mkdtemp(prefix="ccx-")
    with open(os.path.join(directory, "job.inp"), "w") as f:
        f.write(long_deck())
    start = time.monotonic()
    ours, its = os.openpty() if terminal else os.pipe()
    child = subprocess.Popen([ccx, "-i", "job"], cwd=directory, env=environment(threads), stdin=subprocess.DEVNULL, stdout=its)
    os.close(its)
    lines, rest = [], b""
    while True:
        try:
            got = os.read(ours, 65536)
        except OSError:
            # A terminal whose other end closed, on Linux.
            got = b""
        if not got:
            break
        *whole, rest = (rest + got).split(b"\n")
        lines += [(round(time.monotonic() - start, 2), line.decode(errors="replace").strip()[:90]) for line in whole if line.strip()]
    os.close(ours)
    child.wait()
    return {"took": round(time.monotonic() - start, 2), "lines": lines}


def full_disk(ccx, threads, small):
    """Runs on `small`, a nearly full file system, given as a directory on it: as it is, and
    with the space left cut to where the deck fits and the results don't."""
    deck = cube("C3D10", (6, 6, 6))
    rows = {}
    for room in (4_000_000, 1_500_000, 700_000, 60_000, 0):
        directory = os.path.join(small, "job")
        shutil.rmtree(directory, ignore_errors=True)
        os.mkdir(directory)
        with open(os.path.join(directory, "job.inp"), "w") as f:
            f.write(deck)
        filler = os.path.join(small, "filler")
        if os.path.exists(filler):
            os.remove(filler)
        free = shutil.disk_usage(small).free
        try:
            with open(filler, "wb", buffering=0) as f:
                left = max(free - room, 0)
                while left > 0:
                    left -= f.write(bytes(min(left, 65536)))
        except OSError:
            pass
        rows[f"{room} bytes free"] = {"free before": shutil.disk_usage(small).free, **look(run(ccx, None, directory, threads, 120), deck)}
        os.remove(filler)
    return rows


def main():
    ccx = shutil.which(sys.argv[1]) or os.path.abspath(sys.argv[1])
    threads = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    for name, deck in decks():
        folds = shaped(deck) if isinstance(deck, str) and "C3D10" in deck else None
        show(name, {**look(run(ccx, deck, threads=threads, timeout=60), deck), **({} if folds is None else {"least Jacobian at a node": folds})})
    show("no such deck", look(run(ccx, None, threads=threads)))
    long_name = "n" * 129
    show("a name of 129 letters", look(run(ccx, None, threads=threads, name=long_name)))
    held = tempfile.mkdtemp(prefix="ccx-")
    with open(os.path.join(held, "job.inp"), "w") as f:
        f.write(cube())
    os.chmod(held, 0o500)
    show("a directory it can't write", look(run(ccx, None, held, threads)))
    os.chmod(held, 0o700)
    spaced = os.path.join(tempfile.mkdtemp(prefix="ccx-"), "a b \u00e9")
    os.mkdir(spaced)
    show("a directory with a space and an accent", look(run(ccx, cube(), spaced, threads)))
    if sys.platform.startswith("linux"):
        show("memory capped at 300 MB", look(run(ccx, long_deck(), threads=threads, memory=300 << 20, timeout=600)))
        show("memory capped at 1 GB", look(run(ccx, long_deck(), threads=threads, memory=1 << 30, timeout=600)))
    for sent in (signal.SIGTERM, signal.SIGKILL, signal.SIGINT):
        show(f"{sent.name} midway", killed_midway(ccx, threads, sent, 3))
    show("its parent killed", outlives_its_parent(ccx, threads, False))
    show("its parent's group killed", outlives_its_parent(ccx, threads, True))
    show("what it says to a pipe, and when", said_when(ccx, threads, False))
    show("what it says to a terminal, and when", said_when(ccx, threads, True))
    small = os.environ.get("SMALL_DISK")
    if small:
        for name, row in full_disk(ccx, threads, small).items():
            show(f"disk with {name}", row)
    else:
        print("no SMALL_DISK, so no full disk tried", file=sys.stderr)


if __name__ == "__main__":
    main()
