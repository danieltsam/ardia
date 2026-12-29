set -u
t() { n=$1; shift; "$@" > "$RUNNER_TEMP/$n.log" 2>&1; echo "R $n exit $?"; grep -E "^test result|^error|panicked|pin addresses|drop cases:|lost:|lost a pin|by .*Some\(|(true|false): (Some|None)|^test .*FAILED| instead of " "$RUNNER_TEMP/$n.log" | sort -u | head -26 | cut -c1-210 | sed 's/^/R   /'; grep -A8 "^error" "$RUNNER_TEMP/$n.log" | head -20 | sed 's/^/R   /'; }
back() { git apply -R "film/check/$1.patch" && echo "R $1 fix reverted" || { echo "R revert failed"; exit 1; }; }
case $1 in
state)
  T="cargo test -p ardia-state --test integration pin_moves_keep_homes"
  t state-all cargo test -p ardia-state; t state-fix $T; back state; t state-main $T;;
ui)
  U="cargo test -p ardia-ui --lib drop_cases -- --nocapture"
  D="cargo test -p ardia-ui --lib dump_drop_cases -- --ignored"
  t ui-fix $U
  perl -0pi -e 's/for \(scene, ops\) in SCENES \{/for (scene, ops) in SCENES.iter().chain(&[("pins", FOLDERS_OF_PINS)]) {/' crates/ardia-ui/src/tests/drop_cases.rs; grep -c 'chain(&\[("pins"' crates/ardia-ui/src/tests/drop_cases.rs | sed 's/^/R wider dump /'
  DROP_CASES_OUT="$RUNNER_TEMP/fix.json" t dump-fix $D
  back ui; t ui-main $U; grep -c " instead of " "$RUNNER_TEMP/ui-main.log" | sed 's/^/R   lost lines /'
  DROP_CASES_OUT="$RUNNER_TEMP/main.json" t dump-main $D
  for side in fix main; do perl -pi -e 's/(created_at: |expires_at: Some\()\d+/$1T/g' "$RUNNER_TEMP/$side.json"; done
  if cmp "$RUNNER_TEMP/fix.json" "$RUNNER_TEMP/main.json"; then echo "R same arrangement for every enumerated drop, $(wc -c < "$RUNNER_TEMP/fix.json") bytes"; else echo "R arrangements differ"; diff <(tr '{' '\n' < "$RUNNER_TEMP/fix.json") <(tr '{' '\n' < "$RUNNER_TEMP/main.json") | head -30 | cut -c1-220 | sed 's/^/R   /'; fi;;
orders)
  T="cargo test -p ardia-app --test integration apply_moves"
  o() { grep -E -A3 'panicked at|^order ' "$RUNNER_TEMP/$1.log" | cut -c1-900 | sed 's/^/R   /'; }
  t orders-fix $T -- --nocapture; o orders-fix; back app; t orders-main $T -- --nocapture; o orders-main;;
app)
  T="cargo test -p ardia-app --test integration"
  t app-fix $T apply_moves; t app-all $T -- apply control
  back app; t app-main $T apply_moves;;
lint)
  t fmt scripts/gpui-checks.sh fmt; t lint scripts/gpui-checks.sh --touched lint; tail -25 "$RUNNER_TEMP/lint.log" | cut -c1-220 | sed 's/^/R   /'; t clippy scripts/gpui-checks.sh --touched clippy;;
esac
exit 0
