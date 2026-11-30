# A Public Turtle is public as a whole, and its Pages are written as HTML by the server

The user documentation is written in Turtle and has to be read by people without an account and found by search engines. A Share Link does not fit: it is an unguessable address that search engines must not index, made for one Area or Subtree. Instead a setting of the installation, `TURTLE_PUBLIC`, makes the whole Turtle readable without an account: every Area but the Personal Areas (ADR-0008), with its tree, Pages, Attachments, Tags, search and PDF Export. Since one installation serves one Workspace (ADR-0002), what is public is decided by which Turtle something is in, never Area by Area; anything that must stay internal belongs in a Personal Area or in another Turtle. Writing still needs signing in and a Role, and joining is by invitation as in any Turtle. Every screen tells signed-in people the Turtle is public, so nobody writes something internal into it by mistake.

Readers without an account use the ordinary screens, read-only, through the same operations as everyone else (ADR-0005), so the HTTP API gives them exactly what the web app does. They never see Versions, Profiles, a Mention's picture or Profile, the Trash or deleted Areas, because older Versions may hold text removed on purpose and Profiles show email addresses. MCP still needs a Token.

So that every search engine and LLM crawler can read a Page, the server writes the Page's title, description and content as HTML into the web app's page at the Page's own address, the same for every visitor, and the web app takes over from there. This departs from ADR-0007, where nothing is rendered on the server, for Pages and Areas only. A Public Turtle also serves `/sitemap.xml` and a `robots.txt` that admits its Pages and Areas; a Turtle that is not public, or is also a Demo, refuses every crawler.

## Considered Options

- **Share Links made indexable.** Reuses one mechanism, but a Share Link is meant to be unguessable and revocable for one part of an Area; indexing it contradicts both.
- **A public Grant on each Area.** Lets one Area stay closed, but then "this Turtle is public" stops being true, and the warning that keeps internal writing out of it weakens.
- **Leaving rendering to the crawler.** Needs nothing on the server, but only some search engines run JavaScript, and LLM crawlers mostly do not.

## Consequences

- Turning the setting off takes nothing off search engines' indexes; that is why it is the hosting's decision and not a click in the app.
- A Page link to a Page a reader may not read, such as one in a Personal Area, shows without title, as it does for anyone without access.
