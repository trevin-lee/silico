#!/usr/bin/env bash
# Whether all that's compiled into libgmsh.a is on the list of what may be (third_party/gmsh/contents),
# or is Gmsh's own by its notice. Fails on a file that's neither, naming it, and on a line of the
# list that matches nothing, so the list stays what's in the library.
#
#   check-contents.sh CONTENTS SOURCE < FILES
#
# FILES has a path a line, relative to SOURCE: the library's members, and every file of SOURCE the
# compiler read to make them (a header has no member of its own).
set -euo pipefail
export LC_ALL=C
contents=$1 source=$2

paths=() ; used=()
while IFS= read -r line; do
  case $line in '' | '#'*) continue ;; esac
  path=${line%% | *} rest=${line#* | }
  if [ "$path" = "$line" ] || [ "${rest%% | *}" = "$rest" ]; then
    echo "gmsh: a line of $contents isn't \"path | licence | what it is\": $line" >&2
    exit 1
  fi
  paths+=("$path") ; used+=(0)
done < "$contents"

# Gmsh's own: its two lines at the head, and no other copyright in the file. (GPL-2.0-or-later,
# LICENSE.txt.) The program's own words are the one thing let through.
own() {
  local head others
  head=$(head -8 "$1")
  case $head in *"Gmsh - Copyright (C)"*) ;; *) return 1 ;; esac
  case $head in *"See the LICENSE.txt file"*) ;; *) return 1 ;; esac
  others=$(grep -iE 'copyright|public domain' "$1" | grep -vE 'Gmsh - Copyright \(C\)|Copyright \(C\) 1997-20[0-9]+ C\. Geuzaine and J\.-F\. Remacle' || true)
  [ -z "$others" ]
}

bad=0 seen=0
while IFS= read -r file; do
  seen=$((seen + 1))
  found=0
  for i in "${!paths[@]}"; do
    case ${paths[$i]} in
      */) case $file in "${paths[$i]}"*) found=1 ;; esac ;;
      *) if [ "$file" = "${paths[$i]}" ]; then found=1; fi ;;
    esac
    if [ "$found" = 1 ]; then used[$i]=1; break; fi
  done
  if [ "$found" = 1 ]; then continue; fi
  case $file in
    contrib/*) ;;
    *) if [ -f "$source/$file" ] && own "$source/$file"; then continue; fi ;;
  esac
  echo "gmsh: $file is compiled in, and isn't in $contents" >&2
  bad=1
done
for i in "${!paths[@]}"; do
  if [ "${used[$i]}" = 0 ]; then
    echo "gmsh: ${paths[$i]} is in $contents, and nothing compiled in is it" >&2
    bad=1
  fi
done
if [ "$seen" = 0 ]; then
  echo "gmsh: no file was given to check" >&2
  bad=1
fi
exit "$bad"
