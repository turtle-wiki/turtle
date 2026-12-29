Data directories that Releases of Turtle really wrote, one per Release from
0.6.0 on, for the update test in `server/tests/updates.rs`: it starts the
current build on a copy of each and checks that everything in it is still
there and works. So every build is tested against the update from each of
these Releases directly, the ones that skip Releases among them.

Each `vX.Y.Z` holds:

- `data`, the data directory as that Release's server left it when it was
  stopped: the database, the Attachments' files and the search index. Git
  keeps no empty directories, so those the Release had made and not used are
  missing, as Turtle makes them again.
- `credentials.json`, the two accounts' passwords and the Token's value,
  which the test signs in with. They were made up for the fixture alone and
  open nothing else.

## What a fixture holds

What `scripts/make-update-fixture.sh` writes: a Workspace Admin and a
Member; the Areas Platform and Handbook; in Platform a Folder with a Page and
a Page beneath it, two Pages at the top and one in the Trash; a Page with
three Versions, the last written by an Agent through a Token; two Attachments;
Tags; a Comment; and a Page with a Grant of its own, which lets the Member
read that Page alone.

## How each was made

Each with `scripts/make-update-fixture.sh vX.Y.Z`, which builds the server
from the tag as a debug build without the web app, and says so by the commit
in its name.

| Release | Made on | By | Size |
| --- | --- | --- | --- |
| v0.6.0 | 2026-12-09 | `turtle 0.6.0+f1bc981`, built on macOS (aarch64) | 504 KB |
| v0.7.0 | 2026-12-09 | `turtle 0.7.0+24c728b`, built on macOS (aarch64) | 504 KB |
| v0.8.0 | 2026-12-09 | `turtle 0.8.0+9cdd057`, built on macOS (aarch64) | 504 KB |
| v0.9.0 | 2026-12-10 | `turtle 0.9.0+33169ab`, built on Linux (x86_64) | 496 KB |
| v0.10.0 | 2026-12-29 | `turtle 0.10.0+8fa231f`, built on Linux (x86_64) | 504 KB |

## Rules

- A fixture is never changed after it is committed: it is what that Release
  wrote. The test works on a copy. Fixing the script does not change the
  fixtures already made.
- Each stays under about 1 MB, and is committed as it is, without Git LFS.
- The next Release's fixture is added once it is tagged, as
  `docs/releasing.md` says. The test fails once a Release with notes in
  `docs/releases` that is older than the current version has none.
- What is in the Trash is removed 30 days after it was deleted. The test
  therefore sets, in its copy, the time of deleting to now before it starts
  Turtle; nothing else of a copy is touched before Turtle has it.
