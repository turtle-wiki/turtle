#!/usr/bin/env bash
# SessionStart hook: readies a fresh clone in a cloud session the way
# CONTRIBUTING.md readies one by hand. The toolchains come from the
# environment's setup script, scripts/cloud-setup.sh.
set -euo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" != "true" ]; then
  exit 0
fi
cd "$CLAUDE_PROJECT_DIR"

# The pre-commit hook stays off: a session commits and pushes its work even
# where a check cannot pass, such as the IPv6 test in a container without
# IPv6. The Stop hook runs the checks, and CI decides before a merge.

if [ ! -d web/node_modules ]; then
  npm --prefix web ci --no-audit --no-fund >/dev/null
fi
