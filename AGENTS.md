## Checks

`scripts/check.sh` is the definition of done: it runs everything CI runs. Locally the pre-commit hook runs it, so commit to run it. In a cloud session the pre-commit hook is off and the Stop hook runs it instead; a check that cannot pass in the container, such as one needing a network or IPv6 the container lacks, does not stop you committing and pushing: say in the pull request which one fails and why, and CI decides. Coding standards for review are in `CODING_STANDARDS.md`.

Run cargo as `scripts/cargo`, which finds it off PATH. The server is a binary crate: run some of its unit tests with `scripts/cargo test --manifest-path server/Cargo.toml --bin turtle <name>` from the repository root.

## Trying it by hand

`scripts/try.sh` builds, runs and seeds a Turtle of its own on a free port with a fresh data directory, beside any other session's, and prints its address; it runs until stopped. Underneath, `scripts/preview.sh` builds and runs Turtle at `http://127.0.0.1:4100` and `scripts/seed.sh` gives a fresh one an account, Areas and Pages; both take `TURTLE_PORT` and `TURTLE_DATA`. To sign in from a script or the browser console, send `seed-account.json` from the data directory as it is to the `sign_in` operation (`POST /api/sign_in`). To choose a file in the browser pane, for an import or an Attachment, follow `docs/agents/browser-uploads.md`. To measure an import of a large Confluence space, use `scripts/make-confluence-space.py` and `scripts/measure-import.sh`. To take a screenshot for `site/`, use `scripts/site-screenshot.sh`.

## Working unattended

An agent works in this repository only: it pushes its own branch to `turtle-wiki/turtle` and opens a pull request there. It merges only into a branch `release/*`, as `docs/agents/routines.md` says, never into `main`. It publishes no Release and changes no other repository, cloud resource or DNS record. `.claude/settings.json` blocks the irreversible commands and, in a cloud session, keeps a session from ending while `scripts/check.sh` fails; `docs/agents/cloud-sessions.md` describes it.

An agent decides what can be taken back, without asking. What cannot, such as a Release or a data migration, goes to the maintainer as `needs-decision`: see `docs/agents/decisions.md`. The routines that carry an issue from opened to merged into a release branch are in `docs/agents/routines.md`.

## Commits

The commit that finishes an issue ends its message with `Closes #N`. A bare `(#N)` in the title does not close the issue on push. Commits for an unfinished issue use `Refs #N`. A person signs off their commits (`git commit -s`), or CI fails the pull request; see `CONTRIBUTING.md`. An agent in a cloud session commits as `Claude <noreply@anthropic.com>` and does not sign off: a sign-off certifies the Developer Certificate of Origin, which only a person can, so the maintainer signs off the squash commit that brings it into `main`.

## Agent skills

### Issue tracker

Issues and specs live in this repo's GitHub Issues. Before running `gh issue` or `gh pr`, read `docs/agents/issue-tracker.md`. In a cloud session only `gh api` with the REST API works: `gh api repos/turtle-wiki/turtle/issues/<number>` reads an issue and `…/issues/<number>/comments` its comments.

A session that starts work on an issue first labels it `status:in-progress`, so the Kaneo board shows what is being worked on: `gh api --method POST repos/turtle-wiki/turtle/issues/<number>/labels -f 'labels[]=status:in-progress'`, which works locally and in the cloud. Kaneo moves the issue on to In Review when its pull request opens and to Done when it closes; for work in a release branch, that is when the Release reaches `main`.

### Triage labels

The five default triage labels are used unchanged: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`, plus this repo's `needs-decision`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
