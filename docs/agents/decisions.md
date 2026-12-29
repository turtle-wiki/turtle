# Who decides what

An agent decides what can be taken back. The maintainer decides what cannot, and those decisions wait in one queue.

## An agent decides

Anything a revert or a later pull request takes back before it reaches an installation:

- code structure, names, tests and the seams they go through
- operations, API fields and UI before they are in a Release
- texts, glossary terms and ADRs
- triage: labels, agent briefs, closing an issue as `wontfix` (it can be reopened)
- merging a pull request into a release branch, `release/*`, as Merge in `routines.md` says: nothing in it is out until the maintainer merges the release branch into `main`

It decides without asking and without waiting, following `GLOSSARY.md`, `docs/adr/` and `CODING_STANDARDS.md`, and records every choice where the work is: in the agent brief on the issue, or in the pull request under **Decided by an agent**. The maintainer overrules a choice with a comment; the next agent on that issue or pull request follows it.

## The maintainer decides

What takes effect outside the repository or cannot be taken back once out:

- **Deployments and Releases**: a tag, Release notes, anything that publishes. Merging a change under `site/` publishes the website.
- **Data migrations**: a new entry in `MIGRATIONS` in `server/src/store.rs`, or anything else that changes or removes data existing installations hold. A released migration is never edited.
- **What others depend on after a Release**: removing or renaming an operation, an API or MCP field, or an export or import format. `scripts/check.sh` finds such a change to an operation; [compatibility.md](../compatibility.md#the-check) says how to accept one, and an accepted one makes the pull request `needs-decision`.
- **Anything outside the repository**: hosting, DNS, accounts, money, licence and contribution terms.

Merging into `main` stays with the maintainer, and with it the Release: the pull request of a release branch, and any pull request against `main`. A pull request that is ready carries `ready-for-human`.

## The queue

An open decision is the label `needs-decision` on its issue or pull request, with a comment that starts `## Decision needed` and says:

- what is to be decided, in one sentence
- the options, with a recommendation and why
- what the agent did meanwhile

The agent does not wait for the answer. It carries on with everything that does not depend on the decision, and where it can, it builds the irreversible part in the pull request, so the decision is about a concrete change. It never carries out the decision itself. A pull request labelled `needs-decision` is not merged into a release branch until the maintainer has decided.

The maintainer answers with a comment and removes the label. All open decisions: [issues and pull requests labelled `needs-decision`](https://github.com/turtle-wiki/turtle/issues?q=is%3Aopen+label%3Aneeds-decision).
