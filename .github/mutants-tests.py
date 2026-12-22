"""The tests a mutants run gives each mutant when its `tests` input is empty, and how long its
mutants are expected to take (mutants.yml's plan).

    python3 -I .github/mutants-tests.py METADATA MUTANTS
    python3 -I .github/mutants-tests.py --minutes METADATA MUTANTS TESTS

METADATA is `cargo metadata --no-deps --format-version 1` of the tree under test, and MUTANTS
its mutants as `cargo mutants --list` names them ("path:line:col: what was replaced"). The
first form prints two lines: the packages whose tests to run (each a --test-package), or
nothing for every workspace test; and why. The second prints the minutes the mutants are
expected to take on a hosted runner, given TESTS, the packages whose tests each mutant runs,
space-separated, or empty for every workspace test, as the plan settled them.

Only a package that depends on a mutated one, by any kind of dependency and at any depth,
can see a mutant through Cargo, so the mutated packages and those are its tests. That holds
for code tests reach through the libraries they build, not for a binary another package's
tests run by finding it on disk: the worker binaries, which silico-core's worker client
starts beside its own executable without depending on the packages that build them. A
mutant in code linked into a worker binary (a package that depends on silico-worker, or
silico-worker itself, and every package they depend on to build) is left to every workspace
test, which rebuilds every binary.

A mutant's time is mostly its tests', so it's estimated from them, not from how many mutants
there are. Minutes a mutant took on a hosted runner's 4 vCPUs, build and tests, every outcome
counted (a caught one ends at its first failing test, a missed one runs them all, an unviable
one is only built), measured over each shard of the M5 milestone's runs and its PRs' (a
shard's mean, from its outcomes.json, 2026-11-28 to 2026-12-04):
- silico-app's tests alone: 0.8 to 2.2 (runs 47078638683, 46855827220, 4 shards each);
- silico-core's and its dependents', some 10,800 tests: 4.1 to 9.7, about 7 (47287494559,
  10 shards; 46170330821 and 46245768318, 4 each);
- every workspace test: 5.8 to 12.3, about 9 (47300845475, 5 shards; 47233810357; c09's
  silico-render 46634040509, 4 shards); then, for the M6 milestone's silico-protocol
  mutants (its batch m13, 488 mutants in 28 shards of runs 50940202409, 50960602260,
  50976422174, 51002960001, 51021596420, and 51049270360, 2026-12-22), 11.3 a mutant (11.7
  a caught one), its shards' means 6.6 to 22.1. The slowest two, 21.5 and 22.1, mostly
  refusal.rs mutants only late tests catch, held 16 and 15 mutants and passed the job's six
  hours, each one mutant short: taken at 14, a shard of 180 minutes holds about 13, which at
  22.1 is about 285 minutes, under the job's 350 with its setup and baseline;
- silico-oracle's mutants, which only its tests catch, each comparing with FreeCAD: 9.4 to
  11.9 (47306665882, 46734021567), when silico-core's mutants beside them were 7.
"""

import json
import os
import sys

WORKER = "silico-worker"

# Minutes a mutant is expected to take, by the tests it runs (the slowest package's figure)
# or, for silico-oracle, by where it is: measured as the docstring says, rounded up. Each
# figure is a measurement, not a rule: a package goes in SLOW_TESTS once its mutants are
# measured slower than OTHER_TESTS (silico-app's and silico-cli's suites drive workers too,
# yet their mutants took 1 to 2 minutes). mutants.yml's plan takes every mutant at 14, the
# slowest figure here, if this script fails: keep the two equal.
EVERY_TEST = 14
SLOW_TESTS = {
    # Measured, or tested with silico-core's (kernel, sketch, render, oracle), at about 7.
    "silico-core": 7,
    "silico-kernel": 7,
    "silico-sketch": 7,
    "silico-render": 7,
    "silico-oracle": 7,
}
OTHER_TESTS = 2
OWN_TESTS_ONLY = {"silico-oracle": 12}


def members_of(metadata):
    """Each member package's metadata by name, and its directory from the root, longest first,
    so a nested package wins."""
    root = metadata["workspace_root"]
    ids = set(metadata["workspace_members"])
    members = {p["name"]: p for p in metadata["packages"] if p["id"] in ids}
    dirs = sorted(
        (
            (os.path.relpath(os.path.dirname(p["manifest_path"]), root), name)
            for name, p in members.items()
        ),
        key=lambda pair: -len(pair[0]),
    )
    return members, dirs


def mutated_packages(dirs, mutants_path):
    """The package of each mutant, in order: None for one in no package of the workspace,
    with its path."""
    found = []
    with open(mutants_path) as f:
        for line in f:
            path = line.split(":", 1)[0].strip()
            if not path:
                continue
            for directory, name in dirs:
                if directory == "." or path == directory or path.startswith(directory + "/"):
                    found.append((name, path))
                    break
            else:
                found.append((None, path))
    return found


def main(metadata_path, mutants_path):
    with open(metadata_path) as f:
        metadata = json.load(f)
    members, dirs = members_of(metadata)
    mutated = set()
    for name, path in mutated_packages(dirs, mutants_path):
        if name is None:
            return "", f"a mutant in {path} is in no package of the workspace: every workspace test"
        mutated.add(name)
    if not mutated:
        return "", "no mutants"
    # The workspace's own dependencies, each with its kind (None: normal, "dev", or "build").
    deps = {
        name: [
            (d["name"], d.get("kind"))
            for d in p["dependencies"]
            if d["name"] in members and d["name"] != name
        ]
        for name, p in members.items()
    }

    def linked(start):
        """start and every package it needs to build: its normal dependencies, linked in,
        and its build-dependencies, whose build scripts can change what it builds."""
        seen, stack = {start}, [start]
        while stack:
            for dep, kind in deps[stack.pop()]:
                if kind in (None, "build") and dep not in seen:
                    seen.add(dep)
                    stack.append(dep)
        return seen

    workers = {
        name
        for name in members
        if name == WORKER or any(dep == WORKER and kind is None for dep, kind in deps[name])
    }
    in_workers = set().union(*(linked(w) for w in workers)) if workers else set()
    hit = sorted(mutated & in_workers)
    if hit:
        verb = "is" if len(hit) == 1 else "are"
        return "", (
            f"{' '.join(hit)} {verb} linked into the worker binaries, which other packages' "
            "tests run from disk: every workspace test"
        )
    dependents = {name: set() for name in members}
    for name in members:
        for dep, _ in deps[name]:
            dependents[dep].add(name)
    reach, stack = set(mutated), list(mutated)
    while stack:
        for dependent in dependents[stack.pop()]:
            if dependent not in reach:
                reach.add(dependent)
                stack.append(dependent)
    return " ".join(sorted(reach)), (
        f"the mutated packages ({' '.join(sorted(mutated))}) and those that depend on them"
    )


def minutes(metadata_path, mutants_path, tests):
    """The minutes the mutants are expected to take, each running the tests of the packages
    named in `tests` (space-separated; empty for every workspace test)."""
    with open(metadata_path) as f:
        metadata = json.load(f)
    _, dirs = members_of(metadata)
    tested = tests.split()
    scope = (
        max(SLOW_TESTS.get(package, OTHER_TESTS) for package in tested) if tested else EVERY_TEST
    )
    # A mutant in no package of the workspace is taken at the slowest figure there is.
    slowest = max([EVERY_TEST, *SLOW_TESTS.values(), *OWN_TESTS_ONLY.values()])
    return sum(
        slowest if name is None else max(scope, OWN_TESTS_ONLY.get(name, 0))
        for name, _ in mutated_packages(dirs, mutants_path)
    )


if __name__ == "__main__":
    if len(sys.argv) == 5 and sys.argv[1] == "--minutes":
        print(minutes(sys.argv[2], sys.argv[3], sys.argv[4]))
    elif len(sys.argv) == 3 and not sys.argv[1].startswith("-"):
        tests, why = main(sys.argv[1], sys.argv[2])
        print(tests)
        print(why)
    else:
        sys.exit(
            "usage: python3 -I .github/mutants-tests.py METADATA MUTANTS\n"
            "       python3 -I .github/mutants-tests.py --minutes METADATA MUTANTS TESTS"
        )
