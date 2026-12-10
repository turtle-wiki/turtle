#!/usr/bin/env bash
# Merges the seven pull requests of Turtle 0.9 one after the other, each with
# Squash and merge and your Signed-off-by, as CONTRIBUTING.md asks.
#
# Run it from a clone of turtle-wiki/turtle, with gh signed in as someone who
# may merge. It leaves your checkout alone and works in a temporary worktree.
# It can be run again after a stop: merged pull requests are skipped.
#
# Why it pushes before each merge: the branches are chained in merge order,
# each holding the ones before it with every conflict resolved once. After a
# squash merge, main holds the previous pull request as one new commit that
# the next branch does not know, so GitHub would see conflicts. The script
# therefore merges main into the next branch keeping the branch's content
# (-s ours, signed off), but only after checking that nothing reached main
# since the previous step but that squash commit. Otherwise it stops.
#
#   SIGNOFF="Signed-off-by: Name <mail>"  overrides the sign-off from git config
#   DRY_RUN=1                             checks everything, pushes and merges nothing
set -euo pipefail

REPO=turtle-wiki/turtle
# pull request : head branch : issue it closes, in merge order
ORDER=(
  301:claude/settings-screen-260:260
  304:claude/ai-and-apps-261:261
  305:claude/change-password-279:279
  300:claude/area-settings-262:262
  299:claude/common-passwords-296:296
  302:claude/password-fields-297:297
  303:claude/reader-password-298:298
)
LAST_BRANCH=claude/reader-password-298
SIGNOFF="${SIGNOFF:-Signed-off-by: $(git config user.name) <$(git config user.email)>}"
DRY_RUN="${DRY_RUN:-}"

say() { printf '\n== %s\n' "$*"; }
die() { printf '\nStopped: %s\n' "$*" >&2; exit 1; }

case "$SIGNOFF" in "Signed-off-by: "*" <"*@*">") ;; *) die "no sign-off: set git config user.name and user.email, or SIGNOFF" ;; esac
git remote get-url origin | grep -q "turtle-wiki/turtle" || die "run this from a clone of $REPO (origin)"

work=$(mktemp -d)
cleanup() { git worktree remove --force "$work" >/dev/null 2>&1 || true; rm -rf "$work"; }
trap cleanup EXIT

branches=()
for entry in "${ORDER[@]}"; do branches+=("$(cut -d: -f2 <<<"$entry")"); done
git fetch --quiet origin main "${branches[@]}"
git worktree add --quiet --detach "$work" origin/main

# A field of a pull request, read with gh's own jq.
field() { gh api "repos/$REPO/pulls/$1" --jq "$2"; }

# Waits until every check on a commit has finished, and fails unless all passed.
wait_for_checks() {
  local sha=$1 waited=0 state
  while :; do
    # "<checks> <still running> <names that did not pass>"
    state=$(gh api "repos/$REPO/commits/$sha/check-runs?per_page=100" --jq \
      '"\(.total_count) \([.check_runs[] | select(.status != "completed")] | length) \([.check_runs[] | select(.status == "completed" and (.conclusion | IN("success","skipped","neutral") | not)) | .name] | join(","))"')
    set -- $state
    if [ "$1" -gt 0 ] && [ "$2" -eq 0 ]; then
      [ -z "${3:-}" ] || die "checks failed on $sha: $3"
      return 0
    fi
    [ "$waited" -lt 3600 ] || die "checks on $sha did not finish within an hour"
    sleep 30; waited=$((waited + 30))
    printf '.'
  done
}

say "Checking before anything is changed"
merged_any=""
for entry in "${ORDER[@]}"; do
  IFS=: read -r pr branch issue <<<"$entry"
  # "<head branch> <merged> <state> <head sha>"
  set -- $(field "$pr" '"\(.head.ref) \(.merged) \(.state) \(.head.sha)"')
  [ "$1" = "$branch" ] || die "#$pr is not from $branch"
  if [ "$2" = true ]; then echo "#$pr already merged"; merged_any=1; continue; fi
  [ "$3" = open ] || die "#$pr is closed without being merged"
  [ "$(git rev-parse "origin/$branch")" = "$4" ] || die "#$pr changed while this ran; run again"
  echo "#$pr open: $(field "$pr" .title)"
done
if [ -z "$merged_any" ]; then
  git merge-base --is-ancestor origin/main "origin/$LAST_BRANCH" \
    || die "main has commits the chained branches do not hold; ask Claude to bring the chain up to date first"
fi
[ -z "$DRY_RUN" ] || { echo; echo "DRY_RUN: all checks passed, nothing pushed or merged."; exit 0; }

expected_main=""   # what main must be when the next pull request is updated
for entry in "${ORDER[@]}"; do
  IFS=: read -r pr branch issue <<<"$entry"
  title=$(field "$pr" .title)
  say "#$pr $title"

  if [ "$(field "$pr" .merged)" = true ]; then
    expected_main=$(field "$pr" .merge_commit_sha)
    echo "already merged as ${expected_main:0:7}"
    continue
  fi

  if [ "$(field "$pr" .base.ref)" != main ]; then
    gh api --silent -X PATCH "repos/$REPO/pulls/$pr" -f base=main
    echo "now targets main"
  fi

  git fetch --quiet origin main "$branch"
  if ! git merge-base --is-ancestor origin/main "origin/$branch"; then
    if [ -n "$expected_main" ] && [ "$(git rev-parse origin/main)" != "$expected_main" ]; then
      die "main is $(git rev-parse --short origin/main), not the squash commit of the previous pull request (${expected_main:0:7}): something else was merged in between. Ask Claude to bring the chain up to date."
    fi
    if [ -n "$expected_main" ]; then
      # Main holds nothing the branch lacks: keep the branch's content as it is.
      git -C "$work" checkout --quiet --detach "origin/$branch"
      git -C "$work" merge --quiet --signoff -s ours --no-edit \
        -m "Merge main into $branch after the previous pull request of 0.9" origin/main
      git -C "$work" diff --quiet "origin/$branch" HEAD || die "updating $branch changed its content"
      git -C "$work" push --quiet origin "HEAD:$branch"
      echo "brought main into $branch"
    fi
  fi

  sha=$(field "$pr" .head.sha)
  printf 'waiting for the checks on %s ' "${sha:0:7}"
  sleep 15
  wait_for_checks "$sha"
  echo " passed"

  message="Closes #$issue"$'\n\n'"Co-authored-by: Claude Opus 5.5 <noreply@anthropic.com>"$'\n'"$SIGNOFF"
  for attempt in 1 2 3 4 5 6; do
    if merged=$(gh api -X PUT "repos/$REPO/pulls/$pr/merge" -f merge_method=squash -f sha="$sha" \
        -f commit_title="$title (#$pr)" -f commit_message="$message" --jq .sha 2>/dev/null); then
      break
    fi
    merged=""
    [ "$attempt" -lt 6 ] && { echo "GitHub is not ready to merge yet, trying again"; sleep 20; }
  done
  [ -n "$merged" ] || die "GitHub refused to merge #$pr; open it to see why"
  expected_main=$merged
  echo "merged as ${merged:0:7}, closes #$issue"
done

say "All seven are merged. Left for 0.9: #306 (the website), then the Release."
