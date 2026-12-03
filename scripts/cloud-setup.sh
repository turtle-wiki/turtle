#!/usr/bin/env bash
# Setup script for the cloud environment Claude Code sessions run Turtle in:
# paste it into the environment's Setup script field, or choose this file
# there. It installs what scripts/check.sh needs that the cloud image may
# lack: Rust stable with clippy, and Node.js 22.18 or newer. It runs before
# the repository's own SessionStart hook, which installs the web app's
# packages. docs/agents/cloud-sessions.md describes the environment.
set -euo pipefail

if ! command -v rustup >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi
rustup toolchain install stable --profile minimal --component clippy
rustup default stable

node_ok() {
  command -v node >/dev/null &&
    node -e 'const [a, b] = process.versions.node.split(".").map(Number); process.exit(a > 22 || (a === 22 && b >= 18) ? 0 : 1)'
}
if ! node_ok; then
  echo "Node.js $(node --version 2>/dev/null || echo 'is missing') is older than 22.18; installing 24 with n, which needs nodejs.org in the environment's allowed domains." >&2
  npm install -g n >/dev/null
  n 24 >/dev/null
fi

cargo --version
node --version
