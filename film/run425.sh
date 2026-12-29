#!/usr/bin/env bash
set -uo pipefail
root=$(mktemp -d "$HOME/vp.XXXXXX"); here=$PWD; export CI=1
npm install --silent --prefix "$root/b" bun@1.4.5 > /tmp/bun.txt 2>&1; export PATH="$root/b/node_modules/.bin:$PATH"
get() { git init -q "$root/$1" && git -C "$root/$1" fetch -q --depth 1 https://github.com/ardia-browser/plugins.git main && git -C "$root/$1" checkout -q FETCH_HEAD && { [ "$1" = old ] || git -C "$root/$1" apply "$here/film/fix.patch"; } && cd "$root/$1/plugins/cli/ts" && bun install --frozen-lockfile --ignore-scripts > "/tmp/i.$1" 2>&1 && sh scripts/build.sh > "/tmp/b.$1" 2>&1 || { tail -5 "/tmp/i.$1" "/tmp/b.$1"; exit 1; }; }
(get old) & (get new) & wait
echo "PROBE $(uname -sm), bun $(bun --version), main $(git -C $root/old rev-parse --short HEAD)"
for k in old new; do bun "$here/film/e2e.ts" "$root/$k/plugins/cli/ts" "$k" 2>&1 | tail -12; done
S=plugins/cli/ts/src/browse/changes/observe.ts
for k in nokeep nocount; do cp -R "$root/new" "$root/$k"; done
sed -i.bak '/error.code === "tab_detached") return;/d' "$root/nokeep/$S"
perl -0pi -e 's/      this\.enabledHere = false;\n    \}\n    this\.counting = true;/      this.enabledHere = false;\n      this.counting = true;\n    }/' "$root/nocount/$S"
cp -R "$root/new" "$root/timeoutkept"; sed -i.bak 's/ && error.code === "tab_detached") return;/ \&\& !(error instanceof ConnectionLost)) return;/' "$root/timeoutkept/$S"
for k in nokeep nocount timeoutkept; do cmp -s "$root/new/$S" "$root/$k/$S" && echo "PROBE $k NOT CHANGED"; done
one() { (cd "$root/$2/plugins/cli/ts" && bun test "./tests/$3.test.ts" > "/tmp/t.$1.${3//\//-}" 2>&1; f="/tmp/t.$1.${3//\//-}"; echo "PROBE $1 $3: $(grep -E '^ *[0-9]+ (pass|fail|skip)$' "$f" | tr -s ' \n' ' ')"; grep -E '^\(fail\)' "$f" | sort -u | sed "s/^/PROBE $1 /"); }
one FIXED new arrival-settles & one NO-KEEP nokeep arrival-settles & one NO-COUNT nocount arrival-settles & wait
one KEEP-AFTER-TIMEOUT timeoutkept arrival-settles & one FIXED new m3/act-ported & one FIXED new m3/action-precision & (one FIXED new browse-settle; one FIXED new perf-wave21; one FIXED new perf-wave4) & wait
exit 0
