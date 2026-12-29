set -euo pipefail
export HOMEBREW_NO_AUTO_UPDATE=1
(command -v ffmpeg && command -v zstd) >/dev/null || brew install -q ffmpeg zstd
mkdir -p target/film target/apps/before target/apps/after
find "$AGENT_DOWNLOADS" -maxdepth 3 | head -40
find "$AGENT_DOWNLOADS" -name artifact.tgz | while read -r packed; do tar -C "$(dirname "$packed")" -xzf "$packed"; done
pick() { find "$AGENT_DOWNLOADS/$1" -name '*.tar.zst' | head -1; }
zstd -dc "$(pick "$1")" | tar -C target/apps/before -xf -
zstd -dc "$(pick "$2")" | tar -C target/apps/after -xf -
find target/apps -maxdepth 2
xattr -cr target/apps
cp scripts/agent/film-flow-lib.mjs target/lib.mjs
for y in $3; do
  cp target/lib.mjs scripts/agent/film-flow-lib.mjs
  PIN_FROM='{"x":80,"y":106}' PIN_TO="{\"x\":80,\"y\":$y}" node film/patch.mjs
  scripts/agent/film-flow --visible --scenario pin-folder-drag --mode light --before target/apps/before/Ardia.app --after target/apps/after/Ardia.app --out target/film/pin-$y.mp4 || echo "film $y exit $?"
done
ls -la target/film
