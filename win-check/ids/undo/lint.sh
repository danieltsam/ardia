#!/usr/bin/env bash
mkdir -p /tmp/mine; mv film win-check/site /tmp/mine/ 2>/dev/null
echo "== moved only"; node --test scripts/gpui-invariants.test.mjs > /tmp/i1.txt 2>&1; echo "exit $?"; awk '/failing tests/{p=1} p' /tmp/i1.txt | cut -c1-300 | head -30
git rm -rq --cached film win-check/site
echo "== also out of the index"; bash win-check/keys/lints.sh; echo "lints exit $?"
