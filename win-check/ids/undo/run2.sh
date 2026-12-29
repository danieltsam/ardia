#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; mkdir -p /tmp/k; cp $B/{homes,small,told_pages}.rs /tmp/k/
cat win-check/ids/undo/undo.rs >> $B/old_key_tests.rs
for v in main mainnote note; do cp /tmp/k/*.rs $B/
  [ $v != note ] && for f in homes small; do cp win-check/ids/undo/main-$f.rs $B/$f.rs; done
  [ $v != main ] && python3 win-check/ids/undo/note.py
  echo "== $v"; cargo test --locked -p ardia-sync --lib -- undo_rows --nocapture > /tmp/p.txt 2>&1; grep -A9 -E '^error' /tmp/p.txt | head -30; grep -E '^UNDO|^test result' /tmp/p.txt | sort | cut -c1-420
done
echo "== all with the note"; cargo test --locked -p ardia-sync --lib > /tmp/p.txt 2>&1; grep -E 'FAILED|panicked|^test result|^error' -A4 /tmp/p.txt | cut -c1-300 | head -40
