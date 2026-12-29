#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); out=$PWD/target/two-film; mkdir -p "$out"; work=$(mktemp -d); repo=$PWD
node --check "$here/film12.mjs"
sudo apt-get update -q >/dev/null 2>&1 || true
sudo DEBIAN_FRONTEND=noninteractive timeout 300 apt-get install -y -q xvfb dbus-x11 libxtst6 mesa-vulkan-drivers x11-utils imagemagick tesseract-ocr xdotool ffmpeg gnome-keyring libsecret-1-0 fonts-dejavu-core libgtk-3-0t64 libnss3 libgbm1 >"$work/apt.log" 2>&1 || { tail -5 "$work/apt.log" | sed 's/^/NOTE apt /'; exit 1; }
sudo sysctl -qw kernel.apparmor_restrict_unprivileged_userns=0 || true
for side in before; do
  find "${AGENT_DOWNLOADS:?}" -name artifact.tgz | while IFS= read -r tar; do mkdir -p "$work/got"; rm -rf -- "${work:?}/got"; mkdir "$work/got"; tar -xzf "$tar" -C "$work/got"; at=$(cat "$work/got/source"); [ "$at" != "${!side:?}" ] || mv "$work/got" "$work/$side-lib"; done
  [ -f "$work/$side-lib/app.so" ] && (cd "$work/$side-lib" && sha256sum -c --quiet sum) || { echo "NOTE FATAL no saved app for $side"; exit 1; }
  at=${!side}; git cat-file -e "$at^{commit}" 2>/dev/null || git fetch -q --depth 1 origin "$at"
  git worktree add -q --detach "$work/$side-src" "$at"; cd "$work/$side-src"
  scripts/linux/fetch-engine.sh --nearest --deepen >"$work/pinned" 2>"$work/fetch.log" || { tail -20 "$work/fetch.log" | sed 's/^/NOTE engine /'; exit 1; }
  python3 scripts/linux/package.py --out "$(tail -1 "$work/pinned")" --app-lib "$work/$side-lib/app.so" --stage-only "$work/$side" --no-ubo-seed --allow-host-glibc >"$work/package.log" 2>&1 || { tail -20 "$work/package.log" | sed 's/^/NOTE package /'; exit 1; }
  cd "$repo"; app=$(find "$work/$side" -path '*bin/ardia' -type f -perm -u+x | sed -n 1p); [ -n "$app" ] || { echo "NOTE FATAL no app for $side"; exit 1; }
  echo "NOTE $side is ${at:0:10}, staged after $SECONDS s"
  ARDIA_TEST_INPUT=1 timeout 3000 node "$here/film12.mjs" "$(cd "$(dirname "$app")/.." && pwd)" "$out" "${mode:?}" 1 >"$work/$side.log" 2>&1 && code=0 || code=$?; grep -a NOTE "$work/$side.log" || { tail -5 "$work/$side.log" | sed 's/^/NOTE log /'; }
  echo "NOTE DONE $mode exit $code after $SECONDS s"; ls "$out" | sed "s/^/NOTE file /"; exit "$code"
done
