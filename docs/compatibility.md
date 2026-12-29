# Compatibility

This page is for people who write clients for Turtle or run it. It says what you will be able to rely on **from Release 1.0.0 on**.

**Turtle is below 1.0, and none of this is promised yet.** Until 1.0.0 is out, any Release may change or remove anything here; its [release notes](releases/) say what. Where this page speaks of 1.x, it means the Releases from 1.0.0 up to 2.0.0.

The promise is: within 1.x, a client written for an earlier Release keeps working, and an update needs nothing done by hand. [ADR-0022](adr/0022-from-1-0-on-what-others-build-on-only-grows.md) records why it is made this way.

## What is public

| What | What stays |
| --- | --- |
| **Operations over HTTP** | `POST /api/<operation>` with JSON in and out: each operation's name, its input and output fields with their types and meaning, whether a read-only Token may call it, and signing in with `Authorization: Bearer <token>`. A refusal keeps its HTTP status and `error.kind`: `not_found`, `not_permitted`, `invalid_input`, `conflict` or `internal`. `turtle catalogue` prints every operation with its schemas. |
| **MCP tools** | The endpoint `/mcp`, with a Token or through OAuth, and one tool for each operation that is not browser-only, under the same name and with the same input and output. The versions of the MCP protocol that Turtle speaks stay; newer ones are added. |
| **Files beside the operations** | `POST /api/uploads`, `GET /api/downloads/{id}`, `GET /api/attachments/{id}`, and `GET` and `PUT /api/pages/{id}/markdown`. |
| **Markdown** | What a Page's Markdown means, as Turtle reads and writes it: GitHub's Markdown as far as Turtle knows it, Callouts, Task lists, Turtle's own Directives, and the `turtle:` addresses of Page links and Mentions. |
| **The Export** | The layout of the ZIP, its frontmatter, `_attachments`, `_comments.json` and `_area.json`, as [ADR-0011](adr/0011-the-export-is-the-format-import-reads.md) describes them. Every 1.x imports the Exports of every earlier 1.x. |
| **The data directory** | As a whole: every 1.x starts on the data directory, or a Backup, of every earlier 1.x and brings it up to date by itself, also when you skip Releases. |
| **Settings and commands** | The environment variables in [settings.md](settings.md), and `turtle backup`, `turtle health`, `turtle --version` and the commands to get back in, with their exit statuses. In the container image also `/data`, port 4100 and the user it runs as. |
| **Addresses** | Pages, also with `.md` appended, Areas, Share Links and `/healthz`. |

## What is not

These may change in any Release, without notice:

- the web app: its screens, its code, what it keeps in the browser, and the WebSocket it edits through (`/ws/…`)
- the routes only the web app or a browser uses, such as `/api/profile_pictures/…` and the pages behind signing in
- what is inside the data directory: the tables and columns of `turtle.db`, how a Page is stored in it, and where files lie. Read and write through the operations instead
- the search index, and in which order search returns what it finds
- log lines, `operator.log`, and what commands print for people, `turtle catalogue` included
- the wording of messages, refusals and descriptions, in every language. Go by `error.kind`
- how a PDF looks
- how fast something is, and how much memory it takes

## What may change within 1.x

**Added, at any time:** an operation, an optional input, a field in an output, a value in a list of values such as the icons, another kind of object where there are several already, a setting with a default, a key in the frontmatter, a file in the Export, a Directive.

So write a client that **passes over what it does not know**: a field, a value, a `kind`. One that stops at an unknown field will break on an addition.

**Not before 2.0:**

- removing or renaming an operation, a field, a value, a setting, a command or a file of the Export
- a new required input, or requiring one that was optional
- taking less in an input, such as no longer `null`, or giving something else in an output, such as `null` where there was always a string
- another meaning under the same name, another default included
- a setting that has to be set for Turtle to start as it did

An operation that has to work differently gets a new name beside the old one, which stays.

**The one exception** is a security hole that cannot be closed any other way. It is then closed in 1.x, breaking as little as possible, and the release notes say so first.

## Going back

Compatibility covers updates, not downgrades. An earlier Release may not start on a data directory a later one has written: when the update changed the database, it refuses and says so, and otherwise it may meet content it does not know.

There is a way back all the same, and it stays within 1.x. Before Turtle changes the database for an update, it keeps it as it was in `turtle.db.before-update`. Stop Turtle, put that copy in the place of `turtle.db`, removing `turtle.db-wal` and `turtle.db-shm` if they are there, and start the earlier Release. What was written since the update is lost, and only the newest such copy is kept. It holds the database alone, so a Backup made with `turtle backup` before you update is the safer way back.

## How something goes

1. A 1.x Release deprecates it. The release notes name it under **Deprecated**, with what to use instead, and the description of an operation or field begins with "Deprecated", which clients and Agents see in the catalogue and in MCP.
2. It keeps working in every later 1.x.
3. 2.0 may remove it. Nothing public goes in 2.0 that no 1.x Release had deprecated, and the notes of 2.0 list all of it.

## The check

This part is for people who change Turtle.

`scripts/check.sh`, and so CI, compares the operations with those of the last Release, kept in `server/compatibility/operations.json`. It fails on what would break a client of that Release and names the operation and the field:

```
This breaks clients of 0.10.0:
  - get_page: output.title is gone
```

An operation or field added since the last Release may still change freely, since nobody has it yet.

If the break is not meant, keep the old form. If it is, accept it:

```bash
npm --prefix web run compatibility -- accept "Why it has to break"
```

That writes it with its reason to `server/compatibility/breaking-changes.json`. Commit the file, and label the pull request `needs-decision`: the maintainer decides on it ([decisions.md](agents/decisions.md)). Below 1.0 such a change can go into any Release. From 1.0 on, the step that prepares a Release ([releasing.md](releasing.md)) refuses it unless the Release is the next major one, or the entry has `"security": true`, added by hand for the exception above.

**What it finds:** an operation, field or listed value that is gone or renamed, a new or newly required input, a type that takes less or gives more than before, a changed default, a tool that MCP or a read-only Token loses.

**What it does not find:** an operation that does something else than before, a refusal of another kind, and anything that is not an operation: the routes for files, the Markdown, the Export, settings, commands and addresses. Those are for tests and review. Updating a data directory is tested apart, by `server/tests/updates.rs`, on what every Release since 0.6.0 really wrote.
