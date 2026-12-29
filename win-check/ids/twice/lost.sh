#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; W=win-check/ids/twice; T=$B/old_key_tests.rs; cp $T /tmp/okt.rs
for v in main first second; do
  cp $W/$v/*.rs $B/
  if [ $v = main ]; then
    python3 - <<'PY'
p = "crates/ardia-sync/src/adapters/pinned/removed_pins.rs"
s = open(p).read()
s += '''
#[cfg(test)]
pub(super) fn left_over_from(_: &str, _: &str) -> LeftOver { LeftOver::default() }
#[cfg(test)]
pub(super) fn noted_pins(_: &mut crate::adapters::AdapterMemory) -> usize { 0 }
'''
open(p, "w").write(s)
PY
  fi
  cp /tmp/okt.rs $T; cat $W/lost.rs >> $T
  if [ $v = main ]; then cat $W/noted_main.rs >> $T; else cat $W/noted.rs >> $T; cat $W/noted_in.rs >> $B/removed_pins.rs; fi
  echo "== $v"; cargo test --locked -p ardia-sync --lib -- trace_lost --nocapture --test-threads=1 > /tmp/p.txt 2>&1
  grep -A9 -E '^error' /tmp/p.txt | head -50; grep -E 'LOST|panicked|^test result' /tmp/p.txt | sed 's/^.*LOST /LOST /' | cut -c1-1500
done
