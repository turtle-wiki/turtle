#!/usr/bin/env bash
# Takes a screenshot of the web app for turtle-wiki.app, the way all of the
# site's screenshots are taken: signed in as the seeded account, 1450x840,
# light, saved as WebP in site/assets/screenshots.
#
#   scripts/site-screenshot.sh <name> [<path> [<prepare.js>]]
#
# <name> is the file's name without .webp, numbered after the last one there.
# <path> is where in the app to go, "/" if absent. <prepare.js>, if given, is
# run in the page before the picture is taken, as the body of an async
# function, to bring up what the picture shows: open a menu or a dialog, go
# on to a Page by clicking a link.
#
# It needs a seeded Turtle that is running (scripts/try.sh), with the same
# TURTLE_PORT and TURTLE_DATA, and Chrome, Node and cwebp. CHROME names
# another Chrome or Chromium than the one it finds.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ $# -lt 1 ] || [ $# -gt 3 ]; then
  echo "Usage: scripts/site-screenshot.sh <name> [<path> [<prepare.js>]]" >&2
  exit 2
fi
name="${1%.webp}"
path="${2:-/}"
prepare="${3:-}"
base="http://127.0.0.1:${TURTLE_PORT:-4100}"
account="${TURTLE_DATA:-turtle-data-dev}/seed-account.json"
out="site/assets/screenshots/$name.webp"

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
for tool in node cwebp; do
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
trap 'kill "$browser" 2>/dev/null || true; rm -rf "$work"' EXIT

node scripts/lib/site-screenshot.mjs "http://127.0.0.1:$port" "$base" "$account" "$path" "$work/shot.png" "$prepare"
cwebp -quiet -q 82 "$work/shot.png" -o "$out"
echo "Wrote $out. Look at it before you commit it."
