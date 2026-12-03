# Sessions nobody watches

Claude Code sessions that work on an issue alone, in the cloud, with nobody approving their commands. What makes that safe and checked lives in the repository, so every session gets it, whoever starts it.

## What the repository enforces

`.claude/settings.json` applies to every Claude Code session in a clone, local or cloud.

- **The mattpocock-skills plugin** is enabled, so the skills the docs in `docs/agents/` speak of (`triage`, `implement`, `tdd`, `code-review`, `pr` and others) are there in a cloud session too.
- **Deny rules** block what cannot be taken back: force pushes, pushes to `main` or of tags (a `v*` tag publishes a Release), `gh pr merge`, `gh release`, `git reset --hard`, `git clean`, `az`, and reading `.env` files and credentials under `~`. A deny rule is checked before auto mode's classifier and cannot be overridden. A prefix rule matches the command as typed, so `git -C . push --force` slips past it; branch protection on `main` is what holds there.
- **SessionStart hook** (`.claude/hooks/prepare-cloud-session.sh`), cloud only: turns on the pre-commit hook (`core.hooksPath`), which a fresh clone lacks, and installs the web app's packages.
- **Stop hook** (`.claude/hooks/check-before-stop.sh`): when a session has changed something, it does not end until `scripts/check.sh` passes; on failure it sends Claude back with the output. It runs in cloud sessions only, or locally with `TURTLE_CHECK_ON_STOP=1`. A working tree the pre-commit hook has passed is not checked again. If Claude stops a second time without changing anything, it is let go, and the failure shows in its report and in CI.

Auto mode's classifier does not read `autoMode` from a repository's settings, so what agents may reach is said in `AGENTS.md`, which it does read.

## The cloud environment

Set once in the environment's settings on claude.ai:

- **Setup script**: `scripts/cloud-setup.sh` (paste it, or choose the file). It installs Rust stable with clippy and checks for Node.js 22.18 or newer.
- **Network**: the default, Limited with package managers allowed, reaches crates.io, npm and GitHub, which is all the checks need. Add `nodejs.org` only if the setup script reports that it has to install Node.js.
- **Secrets**: none. The checks and tests need no keys.

## The work cycle

1. An issue is `ready-for-agent` when it settles every choice that binds other work (see `triage-labels.md`).
2. A session gets the issue, works on its own branch, and opens a pull request that ends its last commit with `Closes #N`. Choices the issue left open it makes itself and lists in the pull request.
3. CI runs the same checks; Auto-fix sends failures back to the session.
4. A review from a fresh context, not the session that wrote it, reads the change against the issue and `CODING_STANDARDS.md`.
5. A maintainer merges. No agent merges.
