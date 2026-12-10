# Settings

This is the reference for Turtle's settings, kept beside the code so that a test holds each default in it to what Turtle starts with. The [documentation](https://docs.turtle-wiki.app) explains how to install and run Turtle. What people set in the app itself is listed in the [settings audit](settings-audit.md).

With Docker, settings go under `environment:` in `compose.yml`, or each with `-e` to `docker run`.

Turtle is configured with environment variables:

| Setting | Default | Meaning |
| --- | --- | --- |
| `TURTLE_DATA` | `turtle-data` in the directory Turtle is started from | The data directory. It is created on the first start and holds the database, `turtle.db`, and the Attachments, each under the hash of its content in `attachments/`. [Backup](#backup) lists everything in it that a backup holds. |
| `TURTLE_HOST` | `127.0.0.1` | The IP address Turtle listens on. The default lets in only connections from the same machine; `0.0.0.0` lets in every IPv4 address, `::` every address. The container image sets `0.0.0.0`. |
| `TURTLE_PORT` | `4100` | The port Turtle listens on. |
| `TURTLE_MAX_ATTACHMENT_MB` | `25` | The largest file, in MB, that can be attached to a Page; the web app refuses a larger one before uploading it. A larger file in an import is left out and reported; an import from Confluence names each one before anything is created. |
| `TURTLE_MAX_IMPORT_MB` | `2048`, `200` for a demo | The largest ZIP, in MB, that can be imported at once. The web app uploads the ZIP as a file ahead of the import ([ADR-0014](adr/0014-a-zip-to-import-is-uploaded-ahead-of-the-operation.md)). It lies in `uploads/` in the data directory until it is imported, an hour at most, so the data directory needs that much room besides what the import brings in. Memory is not what limits an import: it reads the ZIP from its file, holds one Attachment at a time and needs about 25 MB for every 1,000 pages. A reverse proxy in front of Turtle needs to accept requests this large. Each file in the ZIP is still held to `TURTLE_MAX_ATTACHMENT_MB`. A ZIP sent in base64 with the operation instead is held in memory and may be 200 MB at most, over the HTTP API and through MCP alike; every other MCP tool is still held to the size of a file that can be attached. Anyone who can sign in can upload a ZIP this large, which is why a demo takes 200 MB unless this is set; set it lower on any other Turtle open to people not trusted with that much disk. The web app refuses a larger ZIP before uploading it, and runs an import in the background (`start_import`, `start_import_confluence`), showing its progress, so no request stays open while Pages are created. |
| `TURTLE_PUBLIC_URL` | unset | The address people and AI clients reach Turtle at, such as `https://turtle.example.org`, at the root of its host. When set, Claude and other MCP clients can connect with OAuth: a Member pastes `<address>/mcp` into the client and clicks **Allow**. Without it, only Tokens created by hand work at the MCP endpoint. |
| `TURTLE_CLIENT_ADDRESS_HEADER` | unset | Behind a reverse proxy, the header it passes on the client's address in, such as `X-Forwarded-For`. Turtle takes the last address in it, the one the proxy added; behind more than one proxy, name the header the outermost one sets, such as `CF-Connecting-IP` behind Cloudflare. Someone who fails to sign in or to use a single-use link too often in a short time is turned away for 15 minutes, and so is everyone trying an email address after five failed attempts with it; without this setting, everyone behind the proxy counts as one. Leave it unset without a proxy, since anyone can send the header. |
| `TURTLE_SMTP_URL` | unset | The SMTP server Turtle sends mail through, such as `smtps://user:password@smtp.example.org` or `smtp://user:password@smtp.example.org:587?tls=required`. When set, invitations and password reset links are mailed, and a Member who forgot their password can ask for a link on the sign-in screen. A person is also mailed when a Comment mentions them or someone replies in a Thread they wrote in, until they turn these mails off in Settings › Notifications. Needs `TURTLE_MAIL_FROM` and `TURTLE_PUBLIC_URL`. Without it, a Workspace Admin gets each link to pass on by hand. |
| `TURTLE_MAIL_FROM` | unset | The address Turtle's mail comes from, such as `Turtle <turtle@example.org>`. |
| `TURTLE_DEMO_EMAIL` | unset | Makes Turtle a public demo, together with `TURTLE_DEMO_PASSWORD`: the email address of the demo Member, a Member without Workspace Admin whom anyone may sign in as. Every screen then says that this is a demo. |
| `TURTLE_DEMO_PASSWORD` | unset | The demo Member's password. It is shown to everyone. |
| `TURTLE_DEMO_RESET_HOURS` | unset | How many hours pass between resets of the demo, a whole number, for the notice on every screen. Only in demo mode. |
| `TURTLE_PUBLIC` | `false` | `true` makes this a Public Turtle ([ADR-0015](adr/0015-a-public-turtle-is-public-as-a-whole.md)): anyone can read every Area but the Personal Areas without an account, with its Pages, Attachments, Tags, search and PDF Export, and search engines find it through `/sitemap.xml`, `robots.txt` and the Pages' content written into their addresses. They never see Versions, Profiles or the Trash, and MCP still needs a Token. Writing still needs signing in, and every screen tells those signed in that the Turtle is public. Set `TURTLE_PUBLIC_URL` too, so search engines get its full addresses. Turning it off takes nothing off their indexes. A Turtle that is not public, or that is also a demo, refuses every crawler. |
| `TURTLE_BACKUP_LOCAL_REPOSITORIES` | `false` | `true` lets a Workspace Admin make a Git repository on Turtle's own disk its Backup Target, given as an absolute path such as `/backups/wiki.git`, for trying [Backup to Git](backup-to-git.md) out. Otherwise only `https://` addresses are taken: with this on, a Workspace Admin can have Turtle write to any repository its user may write to. |
| `TURTLE_SECRET_KEY` | unset | The key Turtle seals the secrets people give it through the app with, for now a Backup Target's access token ([ADR-0021](adr/0021-a-backup-targets-access-token-is-sealed-with-a-key-from-the-environment.md)): 32 random bytes in base64, as `openssl rand -base64 32` prints. Without it, [Backup to Git](backup-to-git.md) works only with repositories that need no token. Keep it apart from the data directory, as safe as the database, and with any copy of a Backup you restore elsewhere: a token saved with a key that is lost or changed cannot be opened, and a Workspace Admin enters it again. Any other value stops Turtle at start. |
| `TURTLE_OIDC_ISSUER` | unset | Lets people sign in through the organisation's Identity Provider over OpenID Connect, together with `TURTLE_OIDC_CLIENT_ID` and `TURTLE_OIDC_CLIENT_SECRET`: the provider's issuer exactly as its ID tokens name it, such as `https://login.microsoftonline.com/<tenant>/v2.0`. It must be `https`; plain `http` only on a loopback address, for trying it out. Needs `TURTLE_PUBLIC_URL`, since the provider sends people back to `<TURTLE_PUBLIC_URL>/oidc/callback`. Turtle asks the provider for nothing until someone signs in, so it starts while the provider is down. A demo ignores it. [Signing in through an Identity Provider](oidc.md) explains each provider step by step. |
| `TURTLE_OIDC_CLIENT_ID` | unset | The client ID Turtle has at the Identity Provider. |
| `TURTLE_OIDC_CLIENT_SECRET` | unset | The client secret Turtle has at the Identity Provider. Turtle shows it nowhere and never logs it. |
| `TURTLE_OIDC_NAME` | `single sign-on` | What the button on the sign-in screen says after "Sign in with", such as `Microsoft` or `Acme ID`. |
| `TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED` | `false` | `true` trusts the email address in an ID token that does not say whether it is verified, as Microsoft Entra ID's do not. Turtle finds accounts, invitations and allowed email domains by that address, so set it only when the organisation itself controls every address the provider hands out, such as a single-tenant Entra application. An address the provider calls unverified is never trusted. |
| `TURTLE_OIDC_GROUPS_CLAIM` | unset | The ID token claim that lists the groups someone is in at the Identity Provider, commonly `groups`. When set, a Workspace Admin can tie a Group to one of those groups, and Turtle puts people into tied Groups and takes them out each time they sign in through the provider. Unset, no Group can be tied. [Groups from the Identity Provider](oidc.md#groups-from-the-identity-provider) explains it, with its limits. |
| `TURTLE_OIDC_EXTRA_SCOPES` | unset | Scopes to ask the Identity Provider for besides `openid email profile`, separated by spaces, such as `groups` for a provider that sends the groups claim only for it. |
| `TURTLE_LOG_SAVES` | unset | When set, Turtle prints a line for each save of changed Pages and how long it took, to see whether saving keeps up. |

For example:

```bash
TURTLE_DATA=/var/lib/turtle TURTLE_PORT=8080 TURTLE_PUBLIC_URL=https://turtle.example.org ./turtle
```

## Monitoring

`GET /healthz` tells monitoring whether Turtle can serve. Anyone may call it, without signing in, in every Turtle, Public or not:

- `200` with `{"status":"ok","checks":{"database":"ok","data_directory":"ok"}}` when the database answers and a file can be created in the data directory.
- `503` with the same shape when it cannot, each failing check and `status` saying `"fail"`, such as `{"status":"fail","checks":{"database":"fail","data_directory":"ok"}}`. The reason is in Turtle's log; the answer holds nothing else, no Release, path or count.

The check reads the database through a connection of its own, so a long import or export does not hold it up, and writes nothing to the database. It counts as failed if it takes more than 2 seconds. A Public Turtle's `robots.txt` keeps crawlers off it.

`turtle health` asks a running Turtle the same, on the address `TURTLE_HOST` and `TURTLE_PORT` give, as Turtle itself reads them (loopback when `TURTLE_HOST` is `0.0.0.0` or `::`). It prints one line and exits with `0` when Turtle is healthy, `1` when a check fails or nothing answers within 5 seconds. It opens no data directory. The container image runs it as its `HEALTHCHECK`, every 30 seconds, and `compose.yml` does too, so `docker ps` shows whether Turtle is healthy.

To connect other monitoring:

- **Uptime Kuma** and similar: an HTTP monitor on `<address>/healthz`, expecting status `200`.
- **A load balancer or reverse proxy**: its health check on path `/healthz`, healthy on `200`.
- **Kubernetes**: one `httpGet` probe on path `/healthz` and port `4100` serves as both the liveness and the readiness probe; Turtle has no warm-up worth waiting for.

## Backup

`turtle backup <directory>` writes a backup of the Turtle the settings above name, also while Turtle is running on its data directory, and changes nothing in it. The documentation's Pages [Backup](https://docs.turtle-wiki.app/p/8c9e296e418258974eae3d97005940c4/backup) and [Updating](https://docs.turtle-wiki.app/p/203cd1c8a685bc6433a30b38e21357e2/updating) say how to use it, how to restore and how to go back after an update; this is what it does ([ADR-0020](adr/0020-a-backup-is-a-data-directory-turtle-writes-itself.md)).

The directory must not exist yet or be empty. What is written into it is a data directory:

| In a backup | What it is |
| --- | --- |
| `turtle.db` | The database as of one moment, as one file. |
| `attachments/`, `fonts/`, `pdf-logos/`, `profile-pictures/` | Every file that database names: Attachments, uploaded fonts, logos of PDF Styles and Profile pictures. |
| `operator.log` | What was done from the command line, if anything was. |

The search index is not in it: a Turtle started on the backup builds it from the database. Neither are `uploads/`, `downloads/` and `backup-work/`, which do not outlast Turtle stopping, nor `turtle.db.before-update`. To restore, start Turtle with `TURTLE_DATA` naming a copy of the backup.

Run it as the commands below are run: with the same settings, as the same user and with the same `turtle` binary that Turtle runs with. It prints one line saying what it wrote and ends with status 0. When it is refused it says why, leaves the directory as it was and ends with status 1: for a directory that holds files, a data directory without a Turtle, a database of another version than the binary, and when files were removed from Turtle five times in a row while it was writing, which running it again solves. If the data directory itself lacks a file its database names, the backup is written without it, the file is named on standard error and the status is 0.

```bash
docker compose exec turtle turtle backup /backups/2026-12-09
```

`/backups` has to be mounted into the container, and writable by its user `nonroot` (uid 65532): `compose.yml` mounts only `/data` as it comes, that user may create no directory elsewhere, and what is written into the container itself is gone with it.

A newer Turtle updates the database when it first starts on it, and the Release before then refuses that database. So before it changes anything, it keeps the database as it was in `turtle.db.before-update` beside it, and says so in its log. Only the copy from the newest update is kept, so the data directory needs room for the database twice. If the copy cannot be written, Turtle does not update the database and does not start. An update is applied whole or not at all: when it fails, the database is as it was.

Turtle can also keep a copy of every Area but the Personal Areas in a Git repository, written once a day by itself: [Backup to Git](backup-to-git.md). That copy is Exports, readable anywhere and imported again Area by Area; this backup is everything, for restoring the whole Turtle.

## Getting back in

When no Workspace Admin can sign in, because the only one forgot their password and no mail arrives, the last one is gone, or password sign-in for Members is off and the Identity Provider keeps everyone out, whoever runs the server gets back in with the `turtle` binary itself. Each command works on the data directory the settings above name, also while Turtle is running on it, and starts no second Turtle. Run it with the same settings, as the same user and with the same `turtle` binary that Turtle runs with: it reads `TURTLE_DEMO_*` and `TURTLE_OIDC_*` from its own environment, and a binary of another version is refused:

| Command | What it does |
| --- | --- |
| `turtle reset-password <email address>` | Prints a single-use password reset link for the active Member or Guest with that address, working for 24 hours, and mails nothing. With `TURTLE_PUBLIC_URL` set it is the whole address; otherwise put it after the address Turtle is reached at. The new password is set through the link, never on the command line; setting it signs the person out everywhere and revokes their Tokens and connected apps. While password sign-in for Members is off, a Member gets no link: run `turtle allow-password-sign-in` first. |
| `turtle allow-password-sign-in` | Turns password sign-in for Members back on. |
| `turtle make-admin <email address>` | Makes the active Member with that address Workspace Admin. A Guest has to be made a Member first. |

Each prints one line saying what it did and adds that line, with the time in UTC, to `operator.log` in the data directory; the link itself is not kept there. When it is refused, it says why, changes nothing, keeps no line and ends with a status other than 0. When there was nothing to change, such as making a Workspace Admin of someone who is one already, it says so and ends with status 0. A Demo refuses all three.

With Docker, run them in the running container, where `exec` runs the binary directly:

```bash
docker compose exec turtle turtle reset-password ada@example.org
```
