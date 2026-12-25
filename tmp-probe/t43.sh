pixi run occt 2>&1 | tail -1
pixi install -e oracle 2>&1 | tail -1
echo "== check"; pixi run -- cargo fmt --all -- --check 2>&1 | grep "^Diff\|^[+-]" | head; pixi run -- cargo clippy --keep-going -p silico-protocol -p silico-core -p silico-kernel -p silico-oracle --all-targets -- -D warnings 2>&1 | grep -A14 "^error\|warning: .*step_read" | head -150
[ -z "$CHECK" ] || exit 1
echo "== tests"
pixi run -- cargo nextest run -p silico-kernel -p silico-protocol -p silico-core -p silico-oracle --no-fail-fast -E 'test(/step/) | binary(silico-step-worker)' > /tmp/tests.log 2>&1; ok=$?
grep -A9 "FAIL\|Summary\|panicked\|^error" /tmp/tests.log | cut -c1-1500 | head -190
grep "SLOW\|PASS.*[0-9][0-9]\.[0-9]*s" /tmp/tests.log | tail -8
exit $ok
