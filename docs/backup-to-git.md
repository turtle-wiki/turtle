# Backup to Git

Turtle can keep a copy of your knowledge base in a Git repository you own. Once a day, and whenever a Workspace Admin asks, it writes the Export of every Area into the repository and commits what changed. You get a complete, readable copy of your Pages as Markdown files, with the history of every change in Git, on a host you choose. If you ever leave Turtle, or a hosted Turtle goes away, the copy is yours.

This text is for the documentation's **Backup** Page, as its section "Backup to Git", next to backing up the data directory with `turtle backup`. Both work for a hosted and a self-hosted Turtle; they keep different things:

| | Backup to Git | `turtle backup` |
| --- | --- | --- |
| Who sets it up | A Workspace Admin, in Settings | Whoever runs the server |
| What it holds | Every Area but the Personal Areas, as Markdown, with Attachments | Everything: Pages, Versions, Comments, Members, Tokens, settings |
| How often | Once a day by itself, and on **Back up now** | Whenever it is run, for example by cron |
| How it comes back | Import an Area's directory as a ZIP | Start Turtle on a copy of it |
| Readable without Turtle | Yes | No |

## Set it up

Whoever runs Turtle sets `TURTLE_SECRET_KEY` first, the key Turtle seals the access token with ([settings](settings.md)). Without it the settings page says so, and Turtle backs up only to repositories that need no token.

1. **Make a private repository** at your Git host, for example `wiki-backup` on GitHub, GitLab, Gitea or Forgejo. It may be empty.
2. **Make an access token that may write to that repository and nothing else:**
   - GitHub: a fine-grained personal access token for that one repository, with *Contents: Read and write*.
   - GitLab: a project access token of the repository with the role *Developer* and the scope `write_repository`.
   - Gitea and Forgejo: an access token with *repository: Read and Write*. If the host wants your user name with it, put it in the address: `https://yourname@git.example.org/team/wiki-backup.git`.
3. In Turtle, open **Settings › Backup to Git** (only Workspace Admins see it) and enter:
   - the repository's HTTPS address, such as `https://github.com/team/wiki-backup.git`;
   - the branch, `main` if you leave it empty;
   - the access token.
4. Select **Save**, then **Back up now**. The page shows when the last backup ran and how it went, such as *written to the repository as commit 3f2a9c1*.

From then on Turtle backs up by itself a day after the last backup. The page shows when the next one is due.

The access token is never shown again. To change it, enter a new one and save; leave the field empty to keep the one that is set. If you change the address, enter the token again: Turtle does not send a token to a repository it was not given for.

## What is in the repository

The branch holds one directory per Area, named after the Area. Each directory holds that Area's Export: every Page and Folder as a Markdown file named after its title, with its ID, title, place and Tags in the frontmatter, the Pages beneath it in a directory of the same name, and its Attachments in `_attachments`. Links between Pages are relative links, so the files read well on the Git host itself.

- **Personal Areas are left out.** They are private to their Member, also from Workspace Admins.
- **Comments, Versions and the Trash are not in it.** The Git history stands in for Versions: each backup that found a change is one commit.
- **Everything a Workspace Admin can read is in it**, also Pages a Grant keeps from most people. Anyone who can read the repository reads all of it, so keep the repository as private as your Workspace.
- **Turtle owns the branch.** Each backup replaces whatever the branch holds, so a file you add there is gone after the next backup. Use a branch nothing else writes to.

Turtle reads as the Workspace Admin who last saved the settings. If they are no longer a Workspace Admin, backups stop and the page says so; another Workspace Admin saves the settings again to take it over.

## When a backup fails

A backup writes one commit and pushes it, never by force. If anything goes wrong, nothing is written and the branch stays as it was; the next backup tries again. The page says what went wrong:

- *The repository refused the access token*: the token expired, was revoked, or may not write to the repository. Make a new one and enter it.
- *There is no repository at this address*: check the address, and that the token may see the repository.
- *The branch changed while Turtle wrote to it*: something else pushed to the branch. Turtle starts from the branch as it is next time.
- *Turtle could not reach the repository's host*: check the address. A self-hosted Turtle needs to be allowed to connect to the Git host over HTTPS.
- *Turtle's server has no git program*: the container image has it; if you run the binary, install Git on the server.
- *Turtle cannot open the access token*: `TURTLE_SECRET_KEY` is not set, or is not the key the token was saved with. Enter the token again.

## Bring an Area back

Make a ZIP of the files in an Area's directory, not of the directory itself, and import it into an Area (**Import › Markdown**). The Pages, Folders, their order, Tags, Templates and Attachments come back; links between them become Page links again.

To take a copy from an older backup, check out that commit first: `git checkout <commit>`, or download the repository as a ZIP at that commit from the Git host.

## For whoever runs Turtle

- Turtle runs the program `git`. The container image includes it; a server running the binary needs Git installed.
- Turtle connects to the Git host over HTTPS, so it needs to reach it. `HTTPS_PROXY` and `SSL_CERT_FILE` in Turtle's environment are passed on to Git.
- Only `https://` addresses are taken. To try it out with a repository on the server's own disk, set `TURTLE_BACKUP_LOCAL_REPOSITORIES=true` and enter an absolute path such as `/backups/wiki.git` ([settings](settings.md)).
- While a backup runs, Turtle writes the Export into `backup-work/` in the data directory and removes it afterwards, so the data directory needs room for one copy of all Areas.
- The access token is kept in the database, sealed with `TURTLE_SECRET_KEY` ([ADR-0021](adr/0021-a-backup-targets-access-token-is-sealed-with-a-key-from-the-environment.md)). Keep the key apart from the data directory: a database or `turtle backup` without it does not give the token away. If the key is lost or changed, Turtle says so at start, backups stop with *Turtle cannot open the access token*, and a Workspace Admin enters the token again. Generate it with `openssl rand -base64 32`; Turtle refuses to start with a value that is no such key.

## Not yet

Planned for 1.1, as the [roadmap](../ROADMAP.md) says:

- A mail to the Workspace Admins when a backup fails (#335).

Later, when someone needs it; if you do, say so on the issue:

- SSH deploy keys instead of an access token (#332).
- A Member backing up their Personal Area to a repository of their own (#333).
- Leaving the Attachments out, or keeping them in Git LFS (#334).
- More than one Backup Target, other kinds such as S3 or WebDAV, and choosing the time of day (#336).
