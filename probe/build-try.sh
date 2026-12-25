# Sourced: OCCT with every tried change on a switch, and Silico on it.
cp probe/occt-try.patch third_party/occt/patches/0099-probe-try.patch && echo 0099-probe-try.patch >> third_party/occt/series
pixi run occt 2>&1 | tail -5
grep -c silico_try target/occt/src/src/BOPAlgo/BOPAlgo_PaveFiller_6.cxx || { echo NOT PATCHED; exit 1; }
