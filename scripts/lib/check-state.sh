# shellcheck shell=bash
# Sourced by the pre-commit hook and the Stop hook, so that a working tree
# scripts/check.sh has passed on is not checked again when Claude stops.
# Run from inside the repository.

# One hash for everything in the working tree that git would see: tracked
# changes and untracked files that are not ignored, staged or not.
check_state() {
  local index
  index=$(mktemp)
  cp "$(git rev-parse --git-path index)" "$index" 2>/dev/null || true
  GIT_INDEX_FILE="$index" git add -A >/dev/null 2>&1
  GIT_INDEX_FILE="$index" git write-tree
  rm -f "$index"
}

# Per worktree, so parallel sessions do not read each other's results.
check_state_dir() {
  local dir
  dir="$(git rev-parse --git-path turtle-check)"
  mkdir -p "$dir"
  echo "$dir"
}
