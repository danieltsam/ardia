#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned
( bash win-check/keys/lints.sh > /tmp/lints.txt 2>&1; echo "lints exit $?" >> /tmp/lints.txt ) & l=$!
echo "== clippy"; cargo clippy --locked -p ardia-sync -p ardia-state --all-targets -- -D warnings 2>&1 | grep -E '^(error|warning)' -A9 | head -60; a=${PIPESTATUS[0]}
echo "== sync"; cargo test --locked --no-fail-fast -p ardia-sync -p ardia-state > /tmp/sync.txt 2>&1; b=$?; grep -E '^test result|Running' /tmp/sync.txt | cut -c1-160; grep -A7 -E 'FAILED|panicked|^error' /tmp/sync.txt | cut -c1-700 | head -90
wait $l; tail -5 /tmp/lints.txt; cargo fmt --all -- --check > /tmp/fmt 2>&1; h=$?; head -20 /tmp/fmt
echo "== taken out"; python3 win-check/ids/shared/faults.py; g=$?
echo "== apart"; cp $B/{ids,old_key_tests}.rs /tmp/; export KEY_SEEDS=1
python3 - <<'PY' || exit 1
p="crates/ardia-sync/src/adapters/pinned/old_key_tests.rs"; s=open(p).read(); k="holding.min_by_key(|g| g.tab_ids.len())"; assert s.count(k)==1
open(p,"w").write(s.replace(k,"holding.max_by_key(|g| ardia_state::groups::depth(&s.groups, g.id.as_str()))"))
PY
python3 win-check/ids/compare.py && cat win-check/ids/apart.rs >> $B/old_key_tests.rs
cargo test --locked -p ardia-sync --lib -- rules_apart --nocapture > /tmp/apart.txt 2>&1; c=$?
grep -A9 -E '^error' /tmp/apart.txt | head -30; grep -E '^APART|panicked' /tmp/apart.txt | cut -c1-300 | head; cp /tmp/{ids,old_key_tests}.rs $B/
echo "results: clippy=$a sync=$b fmt=$h apart=$c faults=$g"; exit $(( (a+b+h+c+g) > 0 ))
