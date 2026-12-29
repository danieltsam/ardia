#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; W=win-check/ids/twice; T=$B/old_key_tests.rs; cp $T /tmp/okt.rs
for v in main first all; do
  cp $W/$v/*.rs $B/; cp /tmp/okt.rs $T; cat $W/probe.rs >> $T
  if [ $v = main ]; then cat $W/noted_main.rs >> $T; else cat $W/noted.rs >> $T; cat $W/noted_in.rs >> $B/removed_pins.rs; fi
  echo "== $v"; cargo test --locked -p ardia-sync --lib -- probe_twice old_key_tests --nocapture --test-threads=4 > /tmp/p.txt 2>&1
  grep -A9 -E '^error' /tmp/p.txt | head -40; grep -E 'TWICE|panicked|left:|right:|^test result' /tmp/p.txt | sed 's/^.*TWICE /TWICE /' | cut -c1-420
done
