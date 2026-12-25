#!/usr/bin/env bash
# Installs what CI needs that pixi doesn't provide, into the runner's home, unless it's there
# already: rustup (rust-toolchain.toml picks the toolchain; GitHub's hosted image has it),
# pixi (.github/actions/prepare puts this version in place first), cargo-nextest, and
# cargo-mutants. Puts them on the job's PATH.
set -euo pipefail

PIXI_VERSION=v0.81.0
# determinism-macos.yml and simulation-macos.yml install the same nextest on macOS: keep them alike.
NEXTEST_VERSION=0.9.146
MUTANTS_VERSION=27.1.0
MUTANTS_SHA256=dfe6dc37d0342c891d2829b5a695aa57c2d0edecef7e7d0399a30cc6e206411e

# Runs a download, a pipeline, up to five times, 10, 20, 30 and 40 s apart: a hosted runner's
# download fails now and then (curl's "error: 618" failed a gate and a mutants run on
# 2026-12-01), and one failure shouldn't fail a gate. Whole pipelines, not curl's own --retry,
# since a retry after part of a file has gone down the pipe would feed the installer its start
# twice. Each function it runs must be one pipeline: bash turns errexit off inside a function
# called from `&&`, so only the last command's status (the pipeline's, under pipefail) counts.
retry() {
  local retry_attempt
  for retry_attempt in 1 2 3 4 5; do
    "$@" && return 0
    [ "$retry_attempt" = 5 ] && break
    echo "tools.sh: attempt $retry_attempt of $1 failed;" \
      "trying again in $((retry_attempt * 10)) s" >&2
    sleep $((retry_attempt * 10))
  done
  return 1
}

# A download that connects and then stalls fails too, so it's tried again instead of holding
# the job until its timeout.
STALL=(--connect-timeout 30 --speed-limit 1024 --speed-time 60)

install_rustup() {
  curl "${STALL[@]}" --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
    sh -s -- -y --no-modify-path --profile minimal --default-toolchain none
}

install_pixi() {
  curl "${STALL[@]}" -fsSL https://pixi.sh/install.sh |
    PIXI_VERSION=$PIXI_VERSION PIXI_NO_PATH_UPDATE=1 bash
}

install_nextest() {
  curl "${STALL[@]}" -LsSf "https://get.nexte.st/$NEXTEST_VERSION/linux" |
    tar zxf - -C "$HOME/.cargo/bin"
}

if [ ! -x "$HOME/.cargo/bin/rustup" ]; then
  retry install_rustup
fi
echo "$HOME/.cargo/bin" >>"$GITHUB_PATH"

if [ "$("$HOME/.pixi/bin/pixi" --version 2>/dev/null)" != "pixi ${PIXI_VERSION#v}" ]; then
  retry install_pixi
fi
echo "$HOME/.pixi/bin" >>"$GITHUB_PATH"

# It prints "cargo-nextest 0.9.146 (<commit> <date>)".
case "$("$HOME/.cargo/bin/cargo-nextest" nextest --version 2>/dev/null | head -1)" in
"cargo-nextest $NEXTEST_VERSION "*) ;;
*) retry install_nextest ;;
esac

# Verified, and moved into place whole: on bench's self-hosted runner, whose home is kept
# between jobs, one job may run it while another is installing it.
if [ "$("$HOME/.cargo/bin/cargo-mutants" mutants --version 2>/dev/null)" != "cargo-mutants $MUTANTS_VERSION" ]; then
  download=$(mktemp -d "$HOME/.cargo/bin/.cargo-mutants.XXXXXX")
  curl "${STALL[@]}" -fsSL --retry 4 --retry-all-errors --retry-delay 10 \
    -o "$download/cargo-mutants.tar.gz" \
    "https://github.com/sourcefrog/cargo-mutants/releases/download/v$MUTANTS_VERSION/cargo-mutants-x86_64-unknown-linux-gnu.tar.gz"
  echo "$MUTANTS_SHA256  $download/cargo-mutants.tar.gz" | sha256sum -c --quiet
  tar zxf "$download/cargo-mutants.tar.gz" -C "$download" cargo-mutants
  mv -f "$download/cargo-mutants" "$HOME/.cargo/bin/cargo-mutants"
  rm -rf "$download"
fi
