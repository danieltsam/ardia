#!/usr/bin/env bash
export CARGO_TERM_COLOR=never; B=crates/ardia-sync/src/adapters/pinned; T=$B/old_key_tests.rs
cat win-check/ids/shared/trace.rs win-check/ids/shared/probe.rs >> $T
cargo test --locked -p ardia-sync --lib -- trace_twice probe_shared a_tab_that_all a_tab_shared a_tab_that_moved --nocapture --test-threads=1 > /tmp/p.txt 2>&1
grep -A9 -E '^error' /tmp/p.txt | head -60; grep -E 'TRACE|SHARE|panicked|left:|right:|FAILED|^test result' /tmp/p.txt | sed 's/^.*TRACE/TRACE/; s/^.*SHARE /SHARE /' | cut -c1-900
