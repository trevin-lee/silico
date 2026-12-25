#!/usr/bin/env bash
# The missed and timed-out mutants the lists given don't account for, one name a line, a
# timed-out one marked " (timed out)": mutants.yml's summary and app-macos.yml's verdict
# both read their misses through it, each with its own lists.
#
#   bash .github/mutants-new.sh --list LIST [--list LIST]... OUTCOMES...
#
# A list's lines are "file | function | description | #PR[ note]", one per mutant (lines
# starting with # are comments): .github/mutants-triaged.txt's, each argued equivalent or
# unreachable, and .github/mutants-macos-only.txt's, each caught by a macOS lane alone,
# its note naming the test (or quit.swift, the egui app's driver) that catches it. A
# mutant cargo-mutants names "file:line:col: description[ in function]" is keyed by its
# file, function, and description, exactly, without the line and column, which move. A key
# missed more times than the lists hold it is new, and each of its misses is printed. An
# OUTCOMES file whose name holds "timeout" holds timed-out mutants. A list or an outcomes
# file that can't be read fails, printing nothing.
set -euo pipefail

lists=()
while [ $# -gt 0 ] && [ "$1" = --list ]; do
  [ $# -ge 2 ] || { echo "mutants-new: --list needs a file" >&2; exit 2; }
  lists+=("$2")
  shift 2
done
[ ${#lists[@]} -gt 0 ] || { echo "mutants-new: no --list given" >&2; exit 2; }
for file in "${lists[@]}" "$@"; do
  [ -r "$file" ] || { echo "mutants-new: can't read $file" >&2; exit 2; }
done

# Every list read before any outcome, each by its index among the arguments, as a list may
# be empty (awk reads no line of an empty file, so FNR can't tell where one ends).
awk -v lists="${#lists[@]}" '
  # The key of a mutant named "file:line:col: description[ in function]".
  function key(name,   c, file, desc, at, off, j, fn, end) {
    c = index(name, ": ")
    file = substr(name, 1, c - 1)
    sub(/:[0-9]+:[0-9]+$/, "", file)
    desc = substr(name, c + 2)
    # The function follows the last " in ".
    at = 0
    off = 0
    while ((j = index(substr(desc, off + 1), " in ")) > 0) { at = off + j; off = at + 3 }
    if (at) return file " | " substr(desc, at + 4) " | " substr(desc, 1, at - 1)
    # A whole function replaced names it; outside a function, there is none.
    fn = ""
    if (desc ~ /^replace ([A-Za-z_]|<impl )/) {
      fn = substr(desc, 9)
      end = index(fn, " -> ")
      if (!end) end = index(fn, " with ")
      fn = substr(fn, 1, end - 1)
    }
    return file " | " fn " | " desc
  }
  BEGIN {
    for (i = 1; i <= lists; i++) listed[ARGV[i]] = 1
  }
  FILENAME in listed {
    if ($0 !~ /^#/ && NF) { sub(/ \| #[0-9]+([ \t][^|]*)?$/, ""); held[$0]++ }
    next
  }
  {
    n++
    name[n] = $0 (FILENAME ~ /timeout/ ? " (timed out)" : "")
    k[n] = key($0)
    seen[k[n]]++
  }
  END { for (i = 1; i <= n; i++) if (seen[k[i]] > held[k[i]]) print name[i] }
' "${lists[@]}" "$@"
