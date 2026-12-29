#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; O=win-check/ids/undo; mkdir -p /tmp/late; cp $B/{told_pages,extract,old_key_tests}.rs /tmp/late/
echo "== suite"; cargo test --locked --no-fail-fast -p ardia-sync -p ardia-sync-merge > /tmp/p.txt 2>&1; grep -E 'FAILED|panicked|^test result|^error' -A6 /tmp/p.txt | cut -c1-300 | head -60
cat $O/rows.rs >> $B/old_key_tests.rs
for v in main late fixlate; do
  case $v in fix*) cp $O/fix-homes.rs $B/homes.rs; cp $O/fix-small.rs $B/small.rs;; *) cp $O/main-homes.rs $B/homes.rs; cp $O/main-small.rs $B/small.rs;; esac
  cp /tmp/late/extract.rs $B/; case $v in *late) ;; *) sed -i 's/!cx.has_pulled() || has_news(cx, k)/{ let _ = (k, has_news); false }/' $B/extract.rs;; esac
  echo "== $v"; cargo test --locked -p ardia-sync --lib -- undo_rows --nocapture > /tmp/p.txt 2>&1; grep -A9 -E '^error' /tmp/p.txt | head -30; grep -E '^UNDO|^test result' /tmp/p.txt | sort | cut -c1-420
done
