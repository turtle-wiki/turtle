# Settings

This is the reference for Turtle's settings, kept beside the code so that a test holds each default in it to what Turtle starts with. The [documentation](https://docs.turtle-wiki.app) explains how to install and run Turtle.

With Docker, settings go under `environment:` in `compose.yml`, or each with `-e` to `docker run`.

Turtle is configured with environment variables:

| Setting | Default | Meaning |
| --- | --- | --- |
| `TURTLE_DATA` | `turtle-data` in the directory Turtle is started from | The data directory. It is created on the first start and holds the database, `turtle.db`, and the Attachments, each under the hash of its content in `attachments/`. |
| `TURTLE_HOST` | `127.0.0.1` | The IP address Turtle listens on. The default lets in only connections from the same machine; `0.0.0.0` lets in every IPv4 address, `::` every address. The container image sets `0.0.0.0`. |
| `TURTLE_PORT` | `4100` | The port Turtle listens on. |
| `TURTLE_MAX_ATTACHMENT_MB` | `25` | The largest file, in MB, that can be attached to a Page; the web app refuses a larger one before uploading it. A larger file in an import is left out and reported; an import from Confluence names each one before anything is created. |
| `TURTLE_MAX_IMPORT_MB` | `2048`, `200` for a demo | The largest ZIP, in MB, that can be imported at once. The web app uploads the ZIP as a file ahead of the import ([ADR-0014](adr/0014-a-zip-to-import-is-uploaded-ahead-of-the-operation.md)). It lies in `uploads/` in the data directory until it is imported, an hour at most, so the data directory needs that much room besides what the import brings in. Memory is not what limits an import: it reads the ZIP from its file, holds one Attachment at a time and needs about 25 MB for every 1,000 pages. A reverse proxy in front of Turtle needs to accept requests this large. Each file in the ZIP is still held to `TURTLE_MAX_ATTACHMENT_MB`. A ZIP sent in base64 with the operation instead is held in memory and may be 200 MB at most, over the HTTP API and through MCP alike; every other MCP tool is still held to the size of a file that can be attached. Anyone who can sign in can upload a ZIP this large, which is why a demo takes 200 MB unless this is set; set it lower on any other Turtle open to people not trusted with that much disk. The web app refuses a larger ZIP before uploading it, and runs an import in the background (`start_import`, `start_import_confluence`), showing its progress, so no request stays open while Pages are created. |
| `TURTLE_PUBLIC_URL` | unset | The address people and AI clients reach Turtle at, such as `https://turtle.example.org`, at the root of its host. When set, Claude and other MCP clients can connect with OAuth: a Member pastes `<address>/mcp` into the client and clicks **Allow**. Without it, only Tokens created by hand work at the MCP endpoint. |
| `TURTLE_CLIENT_ADDRESS_HEADER` | unset | Behind a reverse proxy, the header it passes on the client's address in, such as `X-Forwarded-For`. Turtle takes the last address in it, the one the proxy added; behind more than one proxy, name the header the outermost one sets, such as `CF-Connecting-IP` behind Cloudflare. Someone who fails to sign in or to use a single-use link too often in a short time is turned away for 15 minutes, and so is everyone trying an email address after five failed attempts with it; without this setting, everyone behind the proxy counts as one. Leave it unset without a proxy, since anyone can send the header. |
| `TURTLE_SMTP_URL` | unset | The SMTP server Turtle sends mail through, such as `smtps://user:password@smtp.example.org` or `smtp://user:password@smtp.example.org:587?tls=required`. When set, invitations and password reset links are mailed, and a Member who forgot their password can ask for a link on the sign-in screen. Needs `TURTLE_MAIL_FROM` and `TURTLE_PUBLIC_URL`. Without it, a Workspace Admin gets each link to pass on by hand. |
| `TURTLE_MAIL_FROM` | unset | The address Turtle's mail comes from, such as `Turtle <turtle@example.org>`. |
| `TURTLE_DEMO_EMAIL` | unset | Makes Turtle a public demo, together with `TURTLE_DEMO_PASSWORD`: the email address of the demo Member, a Member without Workspace Admin whom anyone may sign in as. Every screen then says that this is a demo. |
| `TURTLE_DEMO_PASSWORD` | unset | The demo Member's password. It is shown to everyone. |
| `TURTLE_DEMO_RESET_HOURS` | unset | How many hours pass between resets of the demo, a whole number, for the notice on every screen. Only in demo mode. |
| `TURTLE_PUBLIC` | `false` | `true` makes this a Public Turtle ([ADR-0015](adr/0015-a-public-turtle-is-public-as-a-whole.md)): anyone can read every Area but the Personal Areas without an account, with its Pages, Attachments, Tags, search and PDF Export, and search engines find it through `/sitemap.xml`, `robots.txt` and the Pages' content written into their addresses. They never see Versions, Profiles or the Trash, and MCP still needs a Token. Writing still needs signing in, and every screen tells those signed in that the Turtle is public. Set `TURTLE_PUBLIC_URL` too, so search engines get its full addresses. Turning it off takes nothing off their indexes. A Turtle that is not public, or that is also a demo, refuses every crawler. |
| `TURTLE_LOG_SAVES` | unset | When set, Turtle prints a line for each save of changed Pages and how long it took, to see whether saving keeps up. |

For example:

```bash
TURTLE_DATA=/var/lib/turtle TURTLE_PORT=8080 TURTLE_PUBLIC_URL=https://turtle.example.org ./turtle
```
