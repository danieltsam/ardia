#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; W=win-check/ids/twice; O=$W/theirs
cp "$O/crates+ardia-state+src+store.rs" crates/ardia-state/src/store.rs; cp "$O/crates+ardia-sync-merge+src+lib.rs" crates/ardia-sync-merge/src/lib.rs
cp $B/old_key_tests.rs /tmp/okt.rs
for v in main reviewed now; do
  cp $W/$v/*.rs $B/; cp /tmp/okt.rs $B/old_key_tests.rs; [ $v != main ] || sed -i 's/(applied.state, applied.open_elsewhere)/(applied.state, Vec::new())/' $B/old_key_tests.rs; T=crates/ardia-sync/src/moved_pin_tests.rs; cp "$O/crates+ardia-sync+src+moved_pin_tests.rs" $T; cat $W/traced.rs $W/rows.rs >> $T
  if [ $v = main ]; then cp $W/main_tests.rs $B/old_key_tests.rs; echo 'fn noted_there(_: &crate::SyncEngine) -> String { String::new() }' >> $T
  else cat $W/noted_in.rs >> $B/removed_pins.rs; echo 'fn noted_there(e: &crate::SyncEngine) -> String { crate::adapters::pinned::removed_pins::noted_in(&mut e.memory.lock()) }' >> $T; sed -i 's/^mod removed_pins;/pub mod removed_pins;/' $B/mod.rs; fi
  echo "== $v"; cargo test --locked -p ardia-sync --lib -- trace_one_row rows_that_come_back_loose --nocapture --test-threads=2 > /tmp/p.txt 2>&1
  grep -A9 -E '^error' /tmp/p.txt | head -50; grep -E 'ROWS |ROW END|^test result' /tmp/p.txt | sed 's/^.*ROW/ROW/' | cut -c1-1500
done
