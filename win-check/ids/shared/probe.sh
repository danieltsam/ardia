#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; T=$B/old_key_tests.rs
cp $T /tmp/okt.rs; cat win-check/ids/shared/probe.rs >> $T; mkdir -p /tmp/now; cp $B/{apply,ids}.rs /tmp/now/
run() { echo "== $1"; cargo test --locked -p ardia-sync --lib -- probe_shared --nocapture --test-threads=1 > /tmp/p.txt 2>&1; grep -A9 -E '^error' /tmp/p.txt | head -40; grep -E 'SHARE|panicked|^test result' /tmp/p.txt | sed 's/^.*SHARE /SHARE /' | cut -c1-420; }
run derived; cp win-check/ids/shared/main/*.rs $B/; run main; cp /tmp/now/*.rs $B/; cp /tmp/okt.rs $T
echo "== own tests"; cargo test --locked -p ardia-sync --lib 2>&1 | grep -A7 -E '^test result|FAILED|panicked|^error' | cut -c1-500 | head -40
