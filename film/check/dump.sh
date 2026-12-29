set -u
mkdir -p target/film/dumps
perl -0pi -e 's/for \(scene, ops\) in SCENES \{/for (scene, ops) in SCENES.iter().chain(&[("pins", FOLDERS_OF_PINS)]) {/' crates/ardia-ui/src/tests/drop_cases.rs
d() { DROP_CASES_OUT="$PWD/target/film/dumps/$1.json" cargo test -p ardia-ui --lib dump_drop_cases -- --ignored > "$RUNNER_TEMP/$1.log" 2>&1; echo "R $1 exit $?"; perl -pi -e 's/(created_at: |expires_at: Some\()\d+/$1T/g' "target/film/dumps/$1.json"; }
d fix; cargo test -p ardia-ui --lib drop_cases 2>&1 | grep -E "^test result|lost a pin|instead of" | sed "s|^|R |"
git apply -R film/check/placement.patch && d window-only
git apply -R film/check/window.patch && d main
ls -la target/film/dumps
