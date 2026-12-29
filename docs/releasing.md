# Releasing Turtle

A Release of Turtle is a GitHub Release with handwritten notes, ready-built binaries and the container image `ghcr.io/turtle-wiki/turtle:X.Y.Z`. Turtle follows [SemVer](https://semver.org) and stays at 0.x until 1.0. Every Release below 1.0, and every one with a suffix such as `-rc.1`, is published as a pre-release; from 1.0 on a Release without a suffix becomes the latest.

The number comes from one place, `version` in `server/Cargo.toml`. Turtle shows it at the foot of the account menu, prints it with `turtle --version`, names it in the first line it logs and gives it to MCP clients. A build from a tag shows the plain number, such as `0.2.0`, and links its notes; any other build adds the commit it was built from, such as `0.2.0+3f9c2a1`, or `+dev` where no commit is known.

## Steps

1. Bump the version in `server/Cargo.toml`, `server/Cargo.lock` and `web/package.json`. `scripts/cargo check --manifest-path server/Cargo.toml` updates the lock file. Then keep the operations of this Release as the ones later changes are compared with ([compatibility.md](compatibility.md#the-check)):

   ```bash
   npm --prefix web run compatibility -- release
   ```

   It writes `server/compatibility/operations.json` and empties `breaking-changes.json`, printing what was in it for the notes. `scripts/check.sh` fails until it has run. From 1.0 on it refuses a Release that breaks clients without being the next major one. If an operation changes after the bump, restore `server/compatibility` from the commit before the bump (`git checkout <commit> -- server/compatibility`) and run it again, so that it compares with the last Release and not with this one, which nobody has yet.
2. Write the notes in `docs/releases/vX.Y.Z.md` from the template below.
3. Merge both into `main` through a pull request. Where the milestone has a release branch, they are its last pull request, and the release branch's pull request brings them into `main` (`docs/agents/routines.md`).
4. Check the [documentation](https://docs.turtle-wiki.app) against the changes of this Release: describe what is new, saying since which Release ("Since 0.3"), and correct what changed. Replace each screenshot whose caption names an older Turtle and whose screen has changed, with one taken from a Turtle seeded by `scripts/try.sh` and captioned with this Release's number. Check the text of the guides the seed puts in the demo, in `scripts/seed/guides`, as well, and retake their pictures with `scripts/guide-screenshots.sh` when their screens have changed. Settings are described in [settings.md](settings.md), which a test holds to Turtle's defaults.
5. Measure memory with `scripts/measure-memory.py` and compare it with the last run in [memory.md](memory.md); add the run there when a number moved, and look into any step that needs a fifth more.
6. Tag `main` and push the tag:

   ```bash
   git switch main && git pull && git tag vX.Y.Z && git push origin vX.Y.Z
   ```

7. Check what the tag published:
   - the Release, with the notes as its body, three archives and `SHA256SUMS`, under [Releases](https://github.com/turtle-wiki/turtle/releases)
   - that a downloaded archive passes `sha256sum -c SHA256SUMS --ignore-missing` and its binary prints `turtle X.Y.Z` with `--version`
   - the image `ghcr.io/turtle-wiki/turtle:X.Y.Z`, built by the Image workflow

8. Add the fixture of this Release for the update test, and merge it through a pull request:

   ```bash
   scripts/make-update-fixture.sh vX.Y.Z
   ```

   It builds the server from the tag, fills a fresh data directory through the operations and keeps it in `server/tests/fixtures/updates/vX.Y.Z`. Add a line for it to the table in the `README.md` there.

## Updates are tested on real data directories

`server/tests/updates.rs` starts the current build on a copy of the data directory of every Release from 0.6.0 on, kept in `server/tests/fixtures/updates`, and checks that the Pages, Versions, Attachments, Tags, Grants, Tokens, Comments and the Trash in it are still there, that Search finds a Page and that a Page can be edited. It runs with the server's tests, so `scripts/check.sh` and CI run it. Do not tag a Release while it fails on `main`: that Release would not update someone's Turtle.

The same test fails once a Release that is out has no fixture, which is noticed at the latest when the version is bumped for the next one.

`.github/workflows/release.yml` stops before building anything when the tag does not match the version in `server/Cargo.toml` and `web/package.json`, or when `docs/releases/vX.Y.Z.md` is missing. `scripts/check-release-tag.sh vX.Y.Z` runs the same check locally.

## The binaries

Each Release ships Turtle for three targets, each packed as `turtle-X.Y.Z-<target>.tar.gz` with `LICENSE`, the README and `docs/settings.md`:

- `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`, statically linked, so they run on any Linux without a matching glibc
- `aarch64-apple-darwin`

The macOS binary is not signed. macOS blocks it on its first start until the quarantine flag is removed:

```bash
xattr -d com.apple.quarantine turtle
```

## Template for the notes

Leave out a section that has nothing to say, except Updating.

```markdown
One or two sentences on what this Release is about.

## New

- **What a person can now do.** How it works, in a sentence or two.

## Changed

- What works differently than before.

## Breaking

- Which operation, field, setting or format was removed, renamed or changed, and
  what to use instead. From 1.0 on only in a major Release (docs/compatibility.md).

## Deprecated

- What still works and goes with the next major Release, and what to use instead.

## Fixed

- What was wrong and is right now.

## Updating

Say plainly whether Turtle changes the data directory when it starts, and
whether anything has to be done by hand, such as a new setting. Remind people
to keep a backup of the data directory before they update.

## Thanks

To [Name](https://github.com/login) for what they contributed.
```

Contributors from outside the project are named under Thanks, each with a link to their GitHub profile.
