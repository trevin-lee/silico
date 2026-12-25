#!/usr/bin/env bash
# tests/mutants.sh's order_of, the order a mutants run gives each mutant's tests, read by the
# real nextest: this workspace's metadata, and in place of its test binaries scripts that list
# made-up tests and pass each (nextest's --binaries-metadata, so nothing is built). Each case
# says the order the tests must run in, on one thread. And the committed list of slow tests:
# names nextest can take, each once. Needs bash, python3, cargo, and nextest, and fetches no
# crate the build after it doesn't. `pixi run test` runs it.
#
#   pixi run test-ci-decisions   (or bash tests/mutants-order-test.sh)
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/silico-mutants-order.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
# shellcheck source=tests/mutants.sh
source "$repo/tests/mutants.sh"

fail() {
  echo "mutants-order: $*" >&2
  exit 1
}

# A test binary: lists the tests given, and passes each.
binary() {
  local file=$tmp/bin/$1
  shift
  {
    echo '#!/bin/sh'
    echo 'case "$*" in *--ignored*) ;; *--list*) '
    printf "echo '%s: test'\n" "$@"
    echo ';; esac'
  } >"$file"
  chmod +x "$file"
}
mkdir "$tmp/bin"
binary app-lib quick slow_app
binary app-harness draws
binary core-lib quick shared_slow
binary core-tests quick slow_core
binary oracle-tests compares slow_oracle
# As nextest asks for it.
cargo metadata --locked --all-features --format-version 1 --manifest-path "$repo/Cargo.toml" \
  --filter-platform "$(rustc -vV | sed -n 's/^host: //p')" >"$tmp/metadata.json"
python3 -I - "$tmp" <<'PYEOF'
import json, sys
tmp = sys.argv[1]
with open(f"{tmp}/metadata.json") as f:
    ids = {p["name"]: p["id"] for p in json.load(f)["packages"]}
binaries = {}
for file, package, name, kind in [
    ("app-lib", "silico-app", "silico-app", "lib"),
    ("app-harness", "silico-app", "app", "test"),
    ("core-lib", "silico-core", "silico-core", "lib"),
    ("core-tests", "silico-core", "all_document", "test"),
    ("oracle-tests", "silico-oracle", "oracle", "test"),
]:
    binary_id = package if kind == "lib" else f"{package}::{name}"
    binaries[binary_id] = {
        "binary-id": binary_id,
        "binary-name": name.replace("-", "_"),
        "package-id": ids[package],
        "kind": kind,
        "binary-path": f"{tmp}/bin/{file}",
        "build-platform": "target",
    }
meta = {
    "target-directory": f"{tmp}/target",
    "base-output-directories": [],
    "non-test-binaries": {},
    "build-script-out-dirs": {},
    "linked-paths": [],
    "target-platforms": [],
    "target-platform": None,
}
with open(f"{tmp}/binaries.json", "w") as f:
    json.dump({"rust-build-meta": meta, "rust-binaries": binaries}, f)
PYEOF
printf '# a comment\n\nshared_slow\nslow_app\nslow_core\nslow_oracle\nrenamed::since\n' >"$tmp/slow.txt"

# The order the tests run in, with order_of's overrides for the packages given, in the
# tree's own config, as a run's.
order() {
  local slow=$1
  shift
  {
    cat "$repo/.config/nextest.toml"
    printf '\n[profile.silico-mutants]\n'
    order_of "$slow" "$@"
  } >"$tmp/nextest.toml"
  (cd "$repo" && cargo nextest run --config-file "$tmp/nextest.toml" --profile silico-mutants \
    --cargo-metadata "$tmp/metadata.json" --binaries-metadata "$tmp/binaries.json" \
    --test-threads 1 --color never) >"$tmp/run.log" 2>&1 || fail "nextest failed: $(cat "$tmp/run.log")"
  sed -n 's/^ *PASS \[[^]]*\] ([^)]*) //p' "$tmp/run.log"
}
expect() {
  local what=$1 want=$2 got=$3
  [ "$got" = "$want" ] || fail "$what: $(diff <(echo "$want") <(echo "$got") || true)"
}

expect "silico-oracle's mutants" "silico-oracle::oracle compares
silico-app quick
silico-core quick
silico-core::all_document quick
silico-app::app draws
silico-oracle::oracle slow_oracle
silico-app slow_app
silico-core shared_slow
silico-core::all_document slow_core" "$(order "$tmp/slow.txt" silico-oracle)"

# Each tier sets the order and nothing else: a retry or a timeout set here would count load's
# failures as catches.
more=$(order_of "$tmp/slow.txt" silico-core |
  sed -E "/^\$/d; /^\[\[profile\.silico-mutants\.overrides\]\]\$/d; /^filter = '.*'\$/d; /^priority = -?[0-9]+\$/d")
expect "what order_of sets but the order" "" "$more"

# silico-app's harness is its own tests where silico-app is mutated.
expect "silico-app's and silico-core's mutants" "silico-app quick
silico-app::app draws
silico-core quick
silico-core::all_document quick
silico-oracle::oracle compares
silico-app slow_app
silico-core shared_slow
silico-core::all_document slow_core
silico-oracle::oracle slow_oracle" "$(order "$tmp/slow.txt" silico-app silico-core)"

expect "no package known" "silico-app quick
silico-core quick
silico-core::all_document quick
silico-oracle::oracle compares
silico-app::app draws
silico-app slow_app
silico-core shared_slow
silico-core::all_document slow_core
silico-oracle::oracle slow_oracle" "$(order "$tmp/slow.txt")"

# The committed list, whole: nextest takes it (its tests aren't these, so all are quick), and
# each line is a test's name, once.
list=$repo/.github/mutants-slow.txt
expect "the committed list" "silico-oracle::oracle compares
silico-oracle::oracle slow_oracle" "$(order "$list" silico-oracle | head -n 2)"
names=$(grep -v '^#' "$list")
if grep -vE '^[A-Za-z0-9_:]+$' <<<"$names"; then fail "not a test's name in $list (above)"; fi
expect "$list's names, each once and sorted" "$(LC_ALL=C sort -u <<<"$names")" "$names"

echo "mutants-order: passed"
