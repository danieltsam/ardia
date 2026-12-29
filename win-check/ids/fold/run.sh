#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; O=win-check/ids/fold; B=crates/ardia-sync/src/adapters/pinned
for f in $O/crates+*; do cp "$f" "$(basename "$f" | tr + /)"; done
cargo test --locked -p ardia-sync --lib -- --nocapture homes_folder_trace_table > /tmp/p.txt 2>&1
grep -A9 -E '^error' /tmp/p.txt | head -40; grep -E '^TABS|CASE homesstep|^test result|panicked' /tmp/p.txt | cut -c1-900
