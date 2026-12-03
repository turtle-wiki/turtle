#!/usr/bin/env bash
# Stop hook: a session that nobody watches does not end on a working tree
# that fails scripts/check.sh. It runs in cloud sessions, or anywhere
# TURTLE_CHECK_ON_STOP=1 is set; an interactive session has a person to
# notice, and would wait minutes at the end of every turn.
#
# Exit 2 sends Claude back to work with the failure; exit 1 would not.
set -uo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" != "true" ] && [ "${TURTLE_CHECK_ON_STOP:-}" != "1" ]; then
  exit 0
fi

input=$(cat)
field() {
  python3 -c 'import json, sys; v = json.loads(sys.argv[1]).get(sys.argv[2]); print("" if v is None else str(v).lower() if isinstance(v, bool) else v)' "$input" "$1"
}
cwd=$(field cwd)
already_blocked=$(field stop_hook_active)
cd "${cwd:-$CLAUDE_PROJECT_DIR}" || exit 0
root=$(git rev-parse --show-toplevel 2>/dev/null) || exit 0
cd "$root" || exit 0

# Nothing changed against main: nothing to check.
if [ -z "$(git status --porcelain)" ] &&
  git rev-parse --verify --quiet origin/main >/dev/null &&
  [ "$(git rev-list --count origin/main..HEAD)" = 0 ]; then
  exit 0
fi

source scripts/lib/check-state.sh
state=$(check_state)
dir=$(check_state_dir)

if [ "$state" = "$(cat "$dir/passed" 2>/dev/null)" ]; then
  exit 0
fi
# Claude was already sent back once and stops again without changing
# anything: let it end, so the failure shows in its report and in CI.
if [ "$already_blocked" = "true" ] && [ "$state" = "$(cat "$dir/failed" 2>/dev/null)" ]; then
  exit 0
fi

log="$dir/check.log"
if scripts/check.sh >"$log" 2>&1; then
  echo "$state" >"$dir/passed"
  exit 0
fi

echo "$state" >"$dir/failed"
{
  echo "scripts/check.sh fails on the working tree, so the work is not done. Fix what it reports and stop again. Its last lines:"
  tail -n 60 "$log"
} >&2
exit 2
