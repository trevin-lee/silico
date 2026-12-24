#!/usr/bin/env bash
# Temporary (docs/study/simulation-mesher.md's spike): the shapes the meshers are given, as
# the kernel's binary B-reps: Silico's documents rebuilt, and NIST's parts (tests/corpus).
#   bash spike/mesher/shapes.sh OUT      from the tree with OCCT built
set -euo pipefail
out=$1
mkdir -p "$out"
# The dependencies' cache, restored over target/, takes recipe.env with it.
pixi run occt
SPIKE_SHAPES=$out pixi run cargo test -p silico-kernel --test spike_dump -- --nocapture
work=$(mktemp -d "${RUNNER_TEMP:-/tmp}/shapes.XXXXXX")
pixi run env ONLY_MESHKIT=1 bash spike/mesher/build.sh "$work/tools" none
curl -fsSL --retry 5 -o "$work/nist.zip" https://www.nist.gov/system/files/documents/noindex/2024/06/19/NIST-PMI-STEP-Files.zip
echo "8fa78429e6d8d9b0d7681d223b6aa9ec98c3772185c55b1a0e3679b21c181911  $work/nist.zip" | sha256sum -c -
mkdir "$work/nist"
unzip -q -j "$work/nist.zip" '*.stp' -d "$work/nist"
python3 -I - "$work" "$out" <<'P'
import json, os, shutil, subprocess, sys
work, out = sys.argv[1:]
seen = {}
for name in sorted(os.listdir(f"{work}/nist")):
    stem = name[:-4].lower().replace(".", "-")
    stem = stem if stem.startswith("nist") else "nist_" + stem
    d = f"{work}/{stem}"
    os.mkdir(d)
    r = subprocess.run([f"{work}/tools/meshkit", "step", f"{work}/nist/{name}", d, stem], capture_output=True, text=True)
    print(r.stdout.strip(), r.stderr.strip())
    for solid in sorted(os.listdir(d)):
        r = subprocess.run([f"{work}/tools/meshkit", "facts", f"{d}/{solid}"], capture_output=True, text=True)
        if r.returncode:  # a file of triangles alone has no surfaces to measure
            print(f"  {solid}: left out: {r.stderr.strip()[:200]}")
            continue
        f = json.loads(r.stdout)
        same = (len(f["faces"]), round(f["volume"], 3), round(f["area"], 3))  # one part, saved by several programs
        if same in seen:
            print(f"  {solid}: as {seen[same]}")
            continue
        seen[same] = solid
        print(f"  {solid}: {same}, valid {f['valid']}")
        shutil.copy(f"{d}/{solid}", f"{out}/{solid}")
P
ls "$out" | wc -l
