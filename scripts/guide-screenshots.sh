#!/usr/bin/env bash
# Takes the pictures of the guides in scripts/seed/guides again, so they show
# the interface as it is: each <name>.js there brings up what <name>.png
# shows, with scripts/site-screenshot.sh. Some add to the content they show,
# such as a Thread, so give it a Turtle freshly seeded by scripts/try.sh, with
# its TURTLE_PORT and TURTLE_DATA, and look at the pictures before committing
# them.
set -euo pipefail
cd "$(dirname "$0")/.."

for prepare in scripts/seed/guides/*.js; do
  scripts/site-screenshot.sh "${prepare%.js}.png" / "$prepare"
done
