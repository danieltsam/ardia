#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; W=win-check/ids/twice; T=$B/old_key_tests.rs; cat $W/second.rs >> $T
for v in main first; do cp $W/$v/*.rs $B/; echo "== $v"; cargo test --locked -p ardia-sync --lib -- second_round --nocapture --test-threads=1 > /tmp/p.txt 2>&1
grep -A9 -E '^error' /tmp/p.txt | head -40; grep -E 'SECOND|panicked|^test result' /tmp/p.txt | sed 's/^.*SECOND /SECOND /' | cut -c1-420; done
