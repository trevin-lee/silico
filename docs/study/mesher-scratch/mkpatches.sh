set -euo pipefail
src=/tmp/mesher-src
w=$(mktemp -d /tmp/mesher-src/patchwork.XXXXXX)
for m in gmsh netgen; do
  mkdir -p "$w/$m"
  cp -R $src/$m "$w/$m/a"; cp -R $src/$m "$w/$m/b"; cp -R $src/$m "$w/$m/c"
  python3 -I $src/patch_$m.py "$w/$m/b"
  (cd "$w/$m" && diff -ru a b > "$src/$m.patch") || true
  patch -s -d "$w/$m/c" -p1 < "$src/$m.patch"
  diff -r "$w/$m/b" "$w/$m/c" && echo "$m: patch reproduces, $(wc -l < $src/$m.patch) lines, $(grep -c '^+[^+]' $src/$m.patch || true) added, $(grep -c '^-[^-]' $src/$m.patch) removed"
done
grep "^+[^+]" $src/netgen.patch || true
grep -rn "IGES\|StlAPI" "$w/netgen/b/libsrc/occ/"occgeom.* "$w/netgen/b/nglib/" "$w/netgen/b/libsrc/occ/"python* || true
cp $src/gmsh.patch $src/netgen.patch /tmp/silico-mesher/spike/mesher/
