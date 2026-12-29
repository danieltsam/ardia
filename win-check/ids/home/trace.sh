#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; T=$B/old_key_tests.rs; cp $T /tmp/okt.rs; cat win-check/ids/home/trace.rs >> $T
cargo test --locked -p ardia-sync --lib -- trace_homes --nocapture --test-threads=1 > /tmp/p.txt 2>&1
grep -A9 -E '^error' /tmp/p.txt | head -60; grep -E 'HOME (off|DEV)|panicked|^test result' /tmp/p.txt | sed -E 's/^.*HOME (off|DEV)/HOME \1/' | cut -c1-1100; cp /tmp/okt.rs $T
