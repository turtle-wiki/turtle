# Sessions nobody watches

Claude Code sessions that work on an issue alone, in the cloud, with nobody approving their commands. What makes that safe and checked lives in the repository, so every session gets it, whoever starts it.

## What the repository enforces

`.claude/settings.json` applies to every Claude Code session in a clone, local or cloud.

- **The mattpocock-skills plugin** is enabled, so the skills the docs in `docs/agents/` speak of (`triage`, `implement`, `tdd`, `code-review`, `pr` and others) are there in a cloud session too.
- **Deny rules** block what cannot be taken back: force pushes, pushes to `main` or of tags (a `v*` tag publishes a Release), `gh pr merge`, `gh release`, `git reset --hard`, `git clean`, `az`, and reading `.env` files and credentials under `~`. A deny rule is checked before auto mode's classifier and cannot be overridden. A prefix rule matches the command as typed, so `git -C . push --force` slips past it; branch protection on `main` is what holds there. An agent merges into a release branch through the REST API, as Merge in `routines.md` says. No rule tells that call apart from one against `main`: an agent uses the maintainer's GitHub token, so GitHub cannot either, and `AGENTS.md` is what keeps it off `main`.
- **SessionStart hook** (`.claude/hooks/prepare-cloud-session.sh`), cloud only: installs the web app's packages. It leaves the pre-commit hook off, so a session commits and pushes its work even where a check cannot pass in the container.
- **Stop hook** (`.claude/hooks/check-before-stop.sh`): when a session has changed something, it runs `scripts/check.sh` and sends Claude back once with what fails, to fix it or, if it cannot pass in the container, to say so in the pull request. It then sends Claude back until the work is committed and pushed. If Claude stops again without changing anything, as when it cannot push, it is let go, and what is left shows in its report. It runs in cloud sessions only, or locally with `TURTLE_CHECK_ON_STOP=1`. A working tree the pre-commit hook has passed is not checked again.

Auto mode's classifier does not read `autoMode` from a repository's settings, so what agents may reach is said in `AGENTS.md`, which it does read.

## The cloud environment

Set once in the environment's settings on claude.ai:

- **Setup script**: `scripts/cloud-setup.sh` (paste it, or choose the file). It installs Rust stable with clippy and checks for Node.js 22.18 or newer.
- **Network**: the default, Limited with package managers allowed, reaches crates.io, npm and GitHub, which is all the checks need. Add `nodejs.org` only if the setup script reports that it has to install Node.js.
- **Secrets**: none. The checks and tests need no keys.

## Where the checks decide

The checks gate the merge, not the commit. `scripts/check.sh` runs in CI as the required `check` job, with `TURTLE_REQUIRE_IPV6=1` so the one test that skips itself without IPv6, as in a cloud container, runs there. An agent's commits carry no sign-off. An agent merges them into a release branch without one; the maintainer signs off the squash commit of the release branch's pull request into `main`, and so certifies the Release's agent commits (`CONTRIBUTING.md`).

## The work cycle

1. An issue is `ready-for-agent` when it settles every choice that binds other work (see `triage-labels.md`).
2. A session gets the issue, works on its own branch from the milestone's release branch, or from `main` where there is none, and opens a pull request against it that ends its last commit with `Closes #N`. Choices the issue left open it makes itself and lists in the pull request, as it does any check that cannot pass in its container.
3. CI runs the same checks; Auto-fix sends failures back to the session.
4. A review from a fresh context, not the session that wrote it, reads the change against the issue and `CODING_STANDARDS.md`.
5. Once the review has passed it and CI is green, an agent merges it into the release branch with Squash and merge, without a sign-off.
6. The maintainer merges the release branch into `main` with Squash and merge, adding their `Signed-off-by` to the squash commit. No agent merges into `main`.
