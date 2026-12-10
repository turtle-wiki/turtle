# Contributing to Turtle

Thank you for wanting to help. This file is everything you need to know before opening a pull request.

Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md). A vulnerability is reported privately, as the [security policy](SECURITY.md) describes, never in a public issue.

## What is welcome

Pull requests for issues labelled [`good first issue`](https://github.com/turtle-wiki/turtle/labels/good%20first%20issue) or [`help wanted`](https://github.com/turtle-wiki/turtle/labels/help%20wanted) are welcome as they are.

Anything larger starts with an issue, so we can agree on it before you build something that will not be merged. Questions go to [GitHub Discussions](https://github.com/turtle-wiki/turtle/discussions).

## Translate

The web app shows every text from a catalogue, one JSON file per language in [`web/src/i18n`](web/src/i18n): `en.json` is the source, in English, and every other file translates it, such as `de.json`. Translations come in by pull request, like any change.

- **Translate a text**: change its value in the language's file. A key missing there shows in English, so a translation can be finished bit by bit.
- **Add a text**: add its key to `en.json`, named after the file that uses it (`sign_in.forgot` for `SignInScreen.svelte`), and call `t('sign_in.forgot')` in the component, never writing the text into it. Add the translation to the other files if you can; otherwise English shows there until someone does.
- **Add a language**: add `<code>.json` beside `en.json`, then its code and its name in itself to `LANGUAGES` and `LANGUAGE_NAMES` in `web/src/lib/language.ts`, and the catalogue to `CATALOGUES` in `web/src/lib/i18n.svelte.ts`. The language's terms for the glossary go beside each entry of [GLOSSARY.md](GLOSSARY.md), and the server learns the code in `InterfaceLanguage` in `server/src/ops/accounts.rs`, with its catalogue in `server/i18n` added in `server/src/i18n.rs`.

Texts are written in ICU MessageFormat, which translation tools understand: `{name}` is filled in, and `{count, plural, one {# Page} other {# Pages}}` takes the form the language uses for the number. Keep each `{…}` name as English has it. German uses the German term `GLOSSARY.md` gives for each glossary term and nothing else, and addresses the reader with "Sie", preferring wording that needs no address at all ("Titel eingeben"). Content is never translated: titles, names, Tags.

`npm --prefix web test` checks the catalogues: a translation has no key that English lacks and fills in the same values, every key the code uses exists, and no component writes a text of its own.

The server has a catalogue of its own in the same format, in [`server/i18n`](server/i18n): the mails it sends and the sentences an operation is refused with ("Enter a title."), which reach the web app in the reader's language. A refusal is written in English where the code makes it, and found in `en.json` by that sentence, its `{…}` values and all, so its key is only a name for translators. Add each new refusal to `en.json`; a sentence missing in a translation, or in English, arrives in English. Only plain `{name}` values are used there. Operation descriptions, log lines, and what a Token or MCP receives stay English. `scripts/cargo test --manifest-path server/Cargo.toml --bin turtle i18n` checks that a translation has no key English lacks and fills in the same values, and that every refusal written right where an `OpError` is made is in `en.json`.

## How long it takes

Turtle is maintained in a few hours a week, so a review can take a few days.

## Sign off your commits

Every commit is signed off under the [Developer Certificate of Origin](https://developercertificate.org):

```bash
git commit -s
```

This adds a line `Signed-off-by: Your Name <you@example.com>` with the name and email of the commit's author. With it you confirm that you wrote the change, or otherwise have the right to submit it, under the project's license, and that the contribution and your sign-off are kept as a public record.

There is no CLA: your contribution stays yours, licensed under [AGPL-3.0](LICENSE) like the rest of Turtle.

A check on every pull request names any commit without a sign-off and says how to fix it. To sign off the last commit:

```bash
git commit --amend -s --no-edit
```

To sign off every commit on your branch, rebase onto the commit it started from, which the check prints:

```bash
git rebase --signoff <commit the branch started from>
```

Then push again with `git push --force-with-lease`.

### Work by an agent

An agent working alone in a cloud session commits as `Claude <noreply@anthropic.com>` and does not sign off: an agent cannot certify the Developer Certificate of Origin, so the check leaves its commits out on a pull request from a branch of this repository. On a pull request from a fork it checks them like anyone's, since anyone can name that author. The maintainer certifies it instead, when it reaches `main`. The work of a milestone gathers in a release branch, `release/<version>`: an agent merges each reviewed pull request into it with **Squash and merge**, without a sign-off ([docs/agents/routines.md](docs/agents/routines.md)). The maintainer merges the release branch into `main` with **Squash and merge**, as they do any pull request against `main`, and adds their own line to the squash commit's message. The sign-off check skips that pull request, since its commits are the agent's squash commits, each checked when its own pull request entered the release branch:

```
Signed-off-by: Your Name <you@example.com>
```

That line certifies every agent commit of the Release.

GitHub signs commits made on its website, and `main` accepts only signed commits, so nothing reaches `main` but through a merge on GitHub, which only the maintainer makes.

## When a change is done

`scripts/check.sh` passes: it runs everything CI runs. Enable the pre-commit hook once per clone and it runs before each commit:

```bash
git config core.hooksPath .githooks
```

Run cargo as `scripts/cargo`, which finds it when it is not on your `PATH`.

Review also reads the code against [CODING_STANDARDS.md](CODING_STANDARDS.md). Names follow the terms in [GLOSSARY.md](GLOSSARY.md), and the decisions behind Turtle are recorded in [docs/adr/](docs/adr/).

## Commits

A commit that finishes an issue ends its message with `Closes #N`. A commit towards an issue that is not finished yet uses `Refs #N`. A bare `(#N)` in the title does not close the issue.

## Releases

How a Release is made, and the template for its notes, is in [docs/releasing.md](docs/releasing.md).

## AI-assisted contributions

Contributions written with AI are welcome on the same terms: the checks pass, the commits are signed off by you, and the pull request explains in your own words what it changes and why.

## Build

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22.18 or newer. All commands run from the repository root.

Build the web app first, then the server, which embeds it:

```bash
npm --prefix web ci
```

```bash
npm --prefix web run build
```

The web app's types are generated from the server, so this step calls `cargo` as well. Set `CARGO` to the cargo binary if it is not on the `PATH`.

```bash
scripts/cargo build --release --manifest-path server/Cargo.toml
```

The result is `server/target/release/turtle`. It can be copied anywhere and started on its own, configured with the settings in [docs/settings.md](docs/settings.md). How to run Turtle and use it is in the [documentation](https://docs.turtle-wiki.app).

## Develop

```bash
scripts/preview.sh
```

builds Turtle and runs it at <http://127.0.0.1:4100>. In a second terminal,

```bash
scripts/seed.sh
```

gives the fresh Turtle an account, Areas and Pages, and prints the address of a Page. The email and password are in `seed-account.txt` in the data directory, `turtle-data-dev`. Both scripts take `TURTLE_PORT` and `TURTLE_DATA` to run a second Turtle beside the first.

To run the server and its tests on their own, from the repository root:

```bash
scripts/cargo run --manifest-path server/Cargo.toml
```

```bash
scripts/cargo test --manifest-path server/Cargo.toml
```

A debug build embeds whatever `web/dist` holds when it is compiled, and starts without a web app if that directory is missing. After changing the web app, run `npm --prefix web run build` and build the server again. `npm --prefix web test` runs the web app's tests.

`scripts/load-test.sh` runs the load test on demand: 500 people editing at the same time against a release build, with a report on how fast changes reach the others, memory and saving. The last recorded run is in [docs/load-test.md](docs/load-test.md).
