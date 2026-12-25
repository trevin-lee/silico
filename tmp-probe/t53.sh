pixi run occt 2>&1 | tail -1
pixi install -e oracle 2>&1 | tail -1
mkdir -p crates/silico-core/examples && cp tmp-probe/tmp_read.rs tmp-probe/tmp_uses.rs crates/silico-core/examples/
pixi run -- cargo build -q -p silico-kernel --bins 2>&1 | grep "^error" -A9 | tail -30
pixi run -- cargo build -q -p silico-core --example tmp_read --example tmp_uses 2>&1 | grep "^error" -A9 | tail -30
export SILICO_STEP_WORKER=$PWD/target/debug/silico-step-worker
echo "== census"
for i in tmp-probe/*.stp; do target/debug/examples/tmp_read "$i" 2>&1 | cut -c1-520 | tail -2; done
echo "== broken"
ls tmp-probe/*.stp | xargs -P 6 -I{} target/debug/examples/tmp_uses {} 90
echo "== sweep"
JOBS=12 python3 -I tmp-probe/nums.py $PWD/target/debug/examples/tmp_read /tmp/nums tmp-probe
rm -rf crates/silico-core/examples
echo "== corpus"
pixi run corpus 2>&1 | grep -v "^ *Compiling" | tail -4
