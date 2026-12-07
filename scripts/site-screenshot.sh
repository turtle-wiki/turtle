#!/usr/bin/env bash
# Takes a screenshot of the web app for turtle-wiki.app, the way all of the
# site's screenshots are taken: signed in as the seeded account, 1450x840,
# light, saved as WebP in site/assets/screenshots.
#
#   scripts/site-screenshot.sh <name> [<path> [<prepare.js>]]
#
# <name> is the file's name without .webp, numbered after the last one there.
# A <name> ending in .png is a path instead, where the picture is saved as a
# PNG, such as for the guides in scripts/seed/guides.
# <path> is where in the app to go, "/" if absent. <prepare.js>, if given, is
# run in the page before the picture is taken, as the body of an async
# function, to bring up what the picture shows: open a menu or a dialog, go
# on to a Page by clicking a link. What it returns, if anything, is the part
# of the window to keep, as {x, y, width, height} in pixels, with a scale
# below 1 to make the picture smaller.
#
# It needs a seeded Turtle that is running (scripts/try.sh), with the same
# TURTLE_PORT and TURTLE_DATA, and Chrome, Node and, for WebP, cwebp. CHROME names
# another Chrome or Chromium than the one it finds.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ $# -lt 1 ] || [ $# -gt 3 ]; then
  echo "Usage: scripts/site-screenshot.sh <name> [<path> [<prepare.js>]]" >&2
  exit 2
fi
name="${1%.webp}"
out="site/assets/screenshots/$name.webp"
png=false
if [[ "$name" == *.png ]]; then
  out=$name
  png=true
fi
path="${2:-/}"
prepare="${3:-}"
base="http://127.0.0.1:${TURTLE_PORT:-4100}"
account="${TURTLE_DATA:-turtle-data-dev}/seed-account.json"

chrome="${CHROME:-}"
for candidate in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" google-chrome chromium chromium-browser; do
  if [ -z "$chrome" ] && command -v "$candidate" >/dev/null; then
    chrome="$candidate"
  fi
done
if [ -z "$chrome" ]; then
  echo "Chrome was not found. Install it, or name a Chrome or Chromium with CHROME." >&2
  exit 1
fi
tools=(node)
if [ "$png" = false ]; then
  tools+=(cwebp)
fi
for tool in "${tools[@]}"; do
  if ! command -v "$tool" >/dev/null; then
    echo "$tool is not on PATH. Install it and run this again." >&2
    exit 1
  fi
done
if [ ! -f "$account" ]; then
  echo "$account is missing. Start a seeded Turtle with scripts/try.sh and give this script its TURTLE_PORT and TURTLE_DATA." >&2
  exit 1
fi
if [ -n "$prepare" ] && [ ! -f "$prepare" ]; then
  echo "$prepare is missing." >&2
  exit 1
fi

work=$(mktemp -d)
port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
# A profile of its own, so the picture never shows what someone's own Chrome holds.
"$chrome" --headless=new --remote-debugging-port="$port" --user-data-dir="$work/profile" --hide-scrollbars --no-first-run about:blank >/dev/null 2>&1 &
browser=$!
# Chrome's helper processes may still write to its profile a moment after it
# has ended, so removing it is tried again; a leftover temporary directory
# does not fail the picture.
trap 'kill "$browser" 2>/dev/null || true; wait "$browser" 2>/dev/null || true
  for _ in 1 2 3 4 5; do rm -rf "$work" 2>/dev/null && break; sleep 0.5; done; true' EXIT

node scripts/lib/site-screenshot.mjs "http://127.0.0.1:$port" "$base" "$account" "$path" "$work/shot.png" "$prepare"
if [ "$png" = true ]; then
  cp "$work/shot.png" "$out"
else
  cwebp -quiet -q 82 "$work/shot.png" -o "$out"
fi
echo "Wrote $out. Look at it before you commit it."
