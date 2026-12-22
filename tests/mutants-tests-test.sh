#!/usr/bin/env bash
# .github/mutants-tests.py, the tests a mutants run gives each mutant when its `tests` input
# is empty, against a made-up workspace shaped as Silico's is: a protocol every package uses,
# silico-worker and the worker packages built on it (kernel, render), silico-core, which runs
# the workers from disk without depending on them, and mcp, cli, oracle and app above it, the kernel
# and the render worker taking core as a dev-dependency. Each case says which tests it expects, worked by hand from
# that graph. Then the minutes it expects mutants to take with the tests they run (--minutes),
# worked by hand from the figures in its docstring. Needs bash and python3; no network.
# `pixi run test` runs it.
#
#   pixi run test-ci-decisions   (or bash tests/mutants-tests-test.sh)
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/silico-mutants-tests.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "mutants-tests: $*" >&2
  exit 1
}

# The workspace: each package, its directory, and its dependencies (name:kind, kind normal,
# dev, or build). base is what protocol is built from; buildgen, the kernel's build script's.
python3 -I - "$tmp/metadata.json" <<'PYEOF'
import json, sys
root = "/w"
graph = {
    "silico-base": [],
    "silico-protocol": ["silico-base:normal"],
    "silico-buildgen": [],
    "silico-worker": ["silico-protocol:normal"],
    "silico-kernel": ["silico-protocol:normal", "silico-worker:normal", "silico-core:dev", "silico-buildgen:build"],
    "silico-render": ["silico-protocol:normal", "silico-worker:normal", "silico-core:dev"],
    "silico-core": ["silico-protocol:normal", "silico-core:dev"],
    "silico-mcp": ["silico-core:normal"],
    "silico-cli": ["silico-core:normal", "silico-mcp:normal"],
    "silico-oracle": ["silico-core:normal"],
    "silico-app": ["silico-core:normal", "silico-render:normal", "silico-font:normal"],
    "silico-font": [],
    "silico-gen": [],
    "silico-uses-gen": ["silico-gen:build"],
    "silico-top": ["silico-uses-gen:normal"],
}
packages = []
for name, deps in graph.items():
    packages.append({
        "name": name,
        "id": f"path+file://{root}/crates/{name}#0.1.0",
        "manifest_path": f"{root}/crates/{name}/Cargo.toml",
        "dependencies": [
            {"name": d.split(":")[0], "kind": None if d.split(":")[1] == "normal" else d.split(":")[1]}
            for d in deps
        ] + [{"name": "serde", "kind": None}],
    })
packages.append({"name": "serde", "id": "registry+serde#1.0.0", "manifest_path": "/registry/serde/Cargo.toml", "dependencies": []})
json.dump({
    "workspace_root": root,
    "workspace_members": [p["id"] for p in packages if p["name"] != "serde"],
    "packages": packages,
}, open(sys.argv[1], "w"))
PYEOF

passed=0
# expect NAME WANT_TESTS WANT_WHY_PART MUTANT...: the tests and a part of the reason for
# mutants named as `cargo mutants --list` names them.
expect() {
  local name=$1 want=$2 why=$3 got_tests got_why
  shift 3
  printf '%s\n' "$@" >"$tmp/mutants.txt"
  {
    read -r got_tests
    read -r got_why
  } < <(python3 -I "$repo/.github/mutants-tests.py" "$tmp/metadata.json" "$tmp/mutants.txt")
  [ "$got_tests" = "$want" ] || fail "$name: tests \"$got_tests\", not \"$want\""
  case $got_why in
  *"$why"*) ;;
  *) fail "$name: said \"$got_why\", not \"$why\"" ;;
  esac
  passed=$((passed + 1))
}

m() { echo "crates/$1/src/lib.rs:10:5: replace f -> bool with true"; }

# silico-mcp: only the CLI depends on it.
expect mcp "silico-cli silico-mcp" "the mutated packages (silico-mcp) and those that depend on them" "$(m silico-mcp)"
# silico-app: nothing depends on it.
expect app "silico-app" "(silico-app)" "$(m silico-app)"
# silico-font: the app depends on it.
expect font "silico-app silico-font" "(silico-font)" "$(m silico-font)"
# Two packages: the union of their dependents.
expect union "silico-app silico-cli silico-mcp" "(silico-app silico-mcp)" "$(m silico-mcp)" "$(m silico-app)"
# silico-core: its dependents, the kernel's and the render worker's dev-dependencies on it
# among them; a dev-dependency isn't linked into a worker, so core is in none.
expect core "silico-app silico-cli silico-core silico-kernel silico-mcp silico-oracle silico-render" "(silico-core)" "$(m silico-core)"
# A build-dependency counts: the dependent's build script runs the mutated code; and so does
# what depends on the dependent, at any depth.
expect build "silico-gen silico-top silico-uses-gen" "(silico-gen)" "$(m silico-gen)"
# A worker package, silico-worker itself, and what they're built from: every workspace test.
expect kernel "" "silico-kernel is linked into the worker binaries" "$(m silico-kernel)"
expect worker "" "silico-worker is linked into the worker binaries" "$(m silico-worker)"
expect protocol "" "silico-protocol is linked into the worker binaries" "$(m silico-protocol)"
# What a worker is built from at any depth (base, through protocol), and what a worker's
# build script runs (the kernel's build-dependency): every workspace test too.
expect base "" "silico-base is linked into the worker binaries" "$(m silico-base)"
expect buildgen "" "silico-buildgen is linked into the worker binaries" "$(m silico-buildgen)"
# One mutant linked into a worker among others: every workspace test, naming it.
expect mixed "" "silico-render is linked" "$(m silico-app)" "$(m silico-render)"
# A file in a crate's tests or benches is still its package's.
expect nested "silico-cli silico-mcp" "(silico-mcp)" "crates/silico-mcp/src/tools/words.rs:3:1: delete !"
# No mutants, or one in no package: every workspace test.
expect none "" "no mutants"
expect stray "" "a mutant in tools/x.rs is in no package of the workspace" "tools/x.rs:1:1: replace g with ()"
# A package whose name another's begins with isn't taken for it (silico-core vs silico-corex).
expect prefix "" "a mutant in crates/silico-corex/src/lib.rs is in no package" "$(m silico-corex)"

# minutes NAME WANT TESTS MUTANT...: the minutes mutants named as `cargo mutants --list` names
# them are expected to take, each running TESTS' tests (empty: every workspace test). The
# measured figures: 7 a mutant with silico-core's, silico-kernel's, silico-sketch's,
# silico-render's, or silico-oracle's tests among them, 2 with none of those, 14 with every
# workspace test, and 12 for a silico-oracle mutant with fewer tests, 14 with every one.
minutes() {
  local name=$1 want=$2 tests=$3 got
  shift 3
  printf '%s\n' "$@" >"$tmp/mutants.txt"
  got=$(python3 -I "$repo/.github/mutants-tests.py" --minutes "$tmp/metadata.json" "$tmp/mutants.txt" "$tests")
  [ "$got" = "$want" ] || fail "$name: $got minutes, not $want"
  passed=$((passed + 1))
}

core_tests="silico-app silico-cli silico-core silico-kernel silico-mcp silico-oracle silico-render"
# silico-app's mutants with its tests alone: 2 each, 3 × 2.
minutes app 6 "silico-app" "$(m silico-app)" "$(m silico-app)" "$(m silico-app)"
# silico-mcp's with its and the CLI's: 2.
minutes mcp 2 "silico-cli silico-mcp" "$(m silico-mcp)"
# silico-core's with its dependents' (the kernel's and the render worker's among them): 7 each.
minutes core 14 "$core_tests" "$(m silico-core)" "$(m silico-core)"
# An app mutant in that run runs the same tests as core's: 7, not 2.
minutes app-with-core 14 "$core_tests" "$(m silico-core)" "$(m silico-app)"
# Every workspace test: 14 each, whatever the package (protocol's, then the app's).
minutes workspace 28 "" "$(m silico-protocol)" "$(m silico-app)"
# A silico-protocol mutant, which the plan gives every workspace test, alone: 14 (the M6
# milestone's, 22.1 a mutant in its slowest shards, which at 9 passed the job's limit), and
# a kernel one, linked into the worker binaries, the same.
minutes protocol-every 14 "" "$(m silico-protocol)"
minutes kernel-every 14 "" "$(m silico-kernel)"
# One slow package among quick ones decides: the kernel's tests named alone, 7.
minutes kernel 7 "silico-kernel" "$(m silico-kernel)"
minutes mixed-tests 7 "silico-app silico-sketch" "$(m silico-app)"
# Each slow package on its own: the render worker's tests (as #634 asked for them),
# silico-core's, and silico-oracle's asked for a core mutant.
minutes render 7 "silico-render" "$(m silico-render)"
minutes core-alone 7 "silico-core" "$(m silico-core)"
minutes oracle-tests 7 "silico-oracle" "$(m silico-core)"
# A silico-oracle mutant is 12 with its own tests and with core's beside them, core's beside
# it in that run staying at 7 (12 + 12 + 7), and 14 with every workspace test.
minutes oracle 12 "silico-oracle" "$(m silico-oracle)"
minutes oracle-with-core 31 "$core_tests" "$(m silico-oracle)" "$(m silico-oracle)" "$(m silico-core)"
minutes oracle-every 14 "" "$(m silico-oracle)"
# A mutant in no package of the workspace is taken at the slowest figure, 14, beside an app
# one at 2.
minutes stray 16 "silico-app" "tools/x.rs:1:1: replace g with ()" "$(m silico-app)"
# No mutants (an empty line is none): 0.
minutes none 0 "silico-app" ""

echo "mutants-tests: $passed cases passed"
