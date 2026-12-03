#!/usr/bin/env bash
# Stop hook: a session that nobody watches does not end without having run
# scripts/check.sh on its work, nor with work that is not committed and
# pushed. A failing check is reported to Claude once; CI and the person who
# merges decide on it, since some checks cannot pass in every environment.
# It runs in cloud sessions, or anywhere TURTLE_CHECK_ON_STOP=1 is set; an
# interactive session has a person to notice, and would wait minutes at the
# end of every turn.
#
# Exit 2 sends Claude back to work with the message; exit 1 would not.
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

# Nothing changed against main: nothing to check or push.
if [ -z "$(git status --porcelain)" ] &&
  git rev-parse --verify --quiet origin/main >/dev/null &&
  [ "$(git rev-list --count origin/main..HEAD)" = 0 ]; then
  exit 0
fi

source scripts/lib/check-state.sh
state="$(check_state) $(git rev-parse HEAD)"
dir=$(check_state_dir)

# Claude was asked to commit and push and stops again without changing
# anything, as when it cannot push: let it end, so what is left shows in
# its report.
if [ "$already_blocked" = "true" ] && [ "$state" = "$(cat "$dir/blocked" 2>/dev/null)" ]; then
  exit 0
fi
send_back() {
  echo "$1" >&2
  exit 2
}
block() {
  echo "$state" >"$dir/blocked"
  send_back "$1"
}

# The pre-commit hook, where it is on, remembers the trees it passed.
tree=${state%% *}
if [ "$tree" != "$(cat "$dir/passed" 2>/dev/null)" ] && [ "$tree" != "$(cat "$dir/reported" 2>/dev/null)" ]; then
  log="$dir/check.log"
  if scripts/check.sh >"$log" 2>&1; then
    echo "$tree" >"$dir/passed"
  else
    echo "$tree" >"$dir/reported"
    send_back "scripts/check.sh fails on the working tree. Fix what it reports. If it cannot pass in this environment, commit and push anyway and say in the pull request which check fails and why; CI decides. Its last lines:
$(tail -n 60 "$log")"
  fi
fi

if [ -n "$(git status --porcelain)" ]; then
  block "There are changes that are not committed. Commit them on your branch and push it."
fi
branch=$(git symbolic-ref --quiet --short HEAD) || exit 0
if ! upstream=$(git rev-parse --quiet --verify "$branch@{upstream}" 2>/dev/null) ||
  [ "$(git rev-list --count "$upstream..HEAD")" != 0 ]; then
  block "Branch $branch has commits that are not pushed. Push it with git push -u origin $branch."
fi
exit 0
