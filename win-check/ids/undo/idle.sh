#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; cp $B/extract.rs /tmp/e.rs; python3 win-check/ids/undo/idle.py; cp $B/extract.rs /tmp/late.rs
for v in late main; do cp /tmp/late.rs $B/extract.rs; [ $v = main ] && sed -i 's/!cx.has_pulled() || has_news(cx, k)/{ let _ = (k, has_news); false }/' $B/extract.rs
echo "== $v"; cargo test --locked -p ardia-sync --lib -- a_page_opened_in_one_window_goes_out --nocapture --test-threads=1 > /tmp/p.txt 2>&1; grep -A9 -E '^error' /tmp/p.txt | head -30; sed -n '/IDLE start/,$p' /tmp/p.txt | sed 's/chat.example/c/g' | grep -E 'IDLE|TOLD|EXTRACT|test result' | cut -c1-900; done
