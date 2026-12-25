#!/usr/bin/env bash
# The mutants of the code only the egui app's quits on macOS run, which cargo-mutants has no
# Rust test to judge by: each made here, the app built with it, and one way of quitting it
# tried by the driver (crates/silico-app/tests/quit.swift), which has to fail as that mutant
# makes it, in the words given. One the driver passes or fails otherwise, that can't be made, or
# that doesn't build fails this.
# .github/workflows/app-quits-macos.yml runs it, on GitHub's runner alone: it changes the tree
# it's run in, and the driver takes the screen. It goes with the egui app.
#
#   bash .github/app-quits-mutants.sh DRIVER FOLDER
#
# Each is named by its line in .github/mutants-macos-only.txt, which has no line for
# quit.swift but these (tests/mutants-summary-test.sh).
set -euo pipefail

driver=$1 folder=$2 made=0 missed=0
git diff --quiet HEAD -- crates || { echo "crates/ holds changes this would drop" >&2; exit 1; }

mutant() { # mutant QUIT FAILS 'FILE | FUNCTION | DESCRIPTION' FROM TO
  local quit=$1 fails=$2 name=$3 file=${3%% | *} from=$4 to=$5 said
  made=$((made + 1))
  local out=$folder/mutant-$made
  mkdir "$out"
  if ! python3 -I - "$file" "$from" "$to" <<'PY'
import sys
path, old, new = sys.argv[1:]
text = open(path, encoding="utf-8").read()
if text.count(old) != 1:
    sys.exit(f"{path} holds {old!r} {text.count(old)} times")
open(path, "w", encoding="utf-8").write(text.replace(old, new))
PY
  then
    said="NOT MADE"
  elif ! cargo build --quiet -p silico-app --bin silico-app; then
    said="NOT BUILT"
  elif "$driver" target/debug/silico-app "$out" "$quit" >"$out/said"; then
    said="MISSED"
  else
    # What it gave up on, without what the window said then.
    said=$(sed -n 's/^FAILED: \(.*\)\. The window says: .*/\1/p' "$out/said")
    case $said in
    *"$fails"*) said="caught, $said" ;;
    *) said="FAILED OTHERWISE, $said" ;;
    esac
  fi
  git checkout --quiet -- "$file"
  echo "$name: $said"
  case $said in caught*) ;; *) missed=1 ;; esac
}

unasked="Command+Q ended the app with nothing asked"
# By the Dock's Quit: a Command+Q the runner lost would read the same.
goes_on="waited till the Dock's Quit ends the app"
mutant "Command+Q" "$unasked" \
  'crates/silico-app/src/mac_quit.rs | ask_first | replace ask_first -> Result<(), QuitError> with Ok(())' \
  'let ctx = ctx.clone();' 'if true { return Ok(()); } let ctx = ctx.clone();'
mutant "the Dock's Quit" "$goes_on" \
  'crates/silico-app/src/mac_quit.rs | ask_first | delete !' \
  '        !unsaved' '        unsaved'
mutant "Command+Q" "$unasked" \
  'crates/silico-surface/src/quit.rs | QuitRequests::catch_in | delete !' \
  'if !added' 'if added'
mutant "Command+Q" "$unasked" \
  'crates/silico-surface/src/quit.rs | QuitRequests::ask | replace QuitRequests::ask with ()' \
  'MAY_END.set(Some(Rc::new(may_end)));' 'let _ = may_end;'
mutant "the Dock's Quit" "$goes_on" \
  'crates/silico-surface/src/quit.rs | should_terminate | replace should_terminate -> usize with 0' \
  'if now { NOW } else { CANCEL }' '0'
mutant "Command+Q" "$unasked" \
  'crates/silico-surface/src/quit.rs | should_terminate | replace should_terminate -> usize with 1' \
  'if now { NOW } else { CANCEL }' '1'
mutant "the Dock's Quit" "waited till the Dock's Quit, hidden," \
  'crates/silico-surface/src/quit.rs | unhide | replace unhide with ()' \
  '.unhide(None);' ';'
exit $missed
