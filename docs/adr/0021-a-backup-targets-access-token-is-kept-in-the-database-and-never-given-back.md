# A Backup Target's access token is kept in the database and never given back

A Backup Target (#229) writes the Workspace's content to a Git repository by itself, once a day. So Turtle has to hold a credential that lets it write there, between runs and across restarts, and it is the first secret a person gives Turtle through the app rather than through the environment, as the SMTP password and the Identity Provider's client secret are given.

The token is kept in the database, in the `backup_targets` row, as it was entered. No operation gives it back: `list_backup_targets` and every other answer say only whether one is set, so it reaches no browser, log, Export or MCP answer after it was typed. A Workspace Admin who wants to change it enters a new one. A new repository address never keeps the old token, so it is not sent to a host it was not made for.

It reaches `git` as an HTTP header in the environment of the `git` process only (`GIT_CONFIG_KEY_n`/`GIT_CONFIG_VALUE_n`), never on its command line, which other users of the server can read, and never in the address, which `git` prints in its messages.

## Considered Options

- **Encrypted in the database, with a key from the environment** (`TURTLE_SECRET_KEY`): a copy of the database alone would no longer give the token away. But Turtle needs the key whenever it runs, so anyone who can read the data directory of a running Turtle can usually read its environment too; it adds a setting every operator must keep safe and carry to a restored Turtle, and losing it silently breaks the backup. It can be added later without changing anything else here: existing tokens would be encrypted by a migration.
- **Encrypted with a key file in the data directory**: beside the database it protects nothing a copy of the data directory does not also give.
- **Only in the environment** (`TURTLE_BACKUP_GIT_TOKEN`): nothing at rest in Turtle, but a customer of a hosted Turtle, whom this feature is for, cannot set it, and a Workspace Admin could not change it.
- **An SSH deploy key Turtle makes and shows the public half of**: nothing secret is ever typed, and the key can write to one repository only. It needs `ssh` beside `git` and a known-hosts list; it is the better credential and a later addition, kept in the same row.

## Consequences

The token is as safe as the database, which already holds everything the token gives access to a copy of. A Backup written by `turtle backup` holds it too, as it holds Tokens' digests and sessions. The documentation therefore asks for a token that can write to that one repository and nothing else (a GitHub fine-grained token or deploy key, a GitLab project access token), so that a leaked database gives no more than the content it already holds.

Whether secrets given through the app are encrypted at rest is the maintainer's decision; this ADR records the first version as built.
