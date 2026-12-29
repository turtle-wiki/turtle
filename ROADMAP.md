# Roadmap

Where Turtle is heading, in three parts: what has been built, what comes next, and what Turtle will not become.

## Done: the MVP

The MVP is complete: Areas, Pages and Folders, live editing, Versions and the Trash, Search, Roles, Mail, Import and Export, and Agents through MCP. It was tracked in [#1](https://github.com/turtle-wiki/turtle/issues/1) and is described in [docs/mvp.md](docs/mvp.md). [Turtle 0.2.0](https://github.com/turtle-wiki/turtle/releases/tag/v0.2.0) is the first Release with all of it.

## Released since the MVP

- **[0.3](https://github.com/turtle-wiki/turtle/milestone/3): Moving in.** A team can bring its documentation from Confluence and learn Turtle without asking anyone: an import of a Confluence space ([#85](https://github.com/turtle-wiki/turtle/issues/85)) and a first version of the user documentation ([#131](https://github.com/turtle-wiki/turtle/issues/131)). See the [notes](https://github.com/turtle-wiki/turtle/releases/tag/v0.3.0).
- **[0.4](https://github.com/turtle-wiki/turtle/milestone/4): Sharing beyond the team.** Access can be narrower and wider than a whole Area: a Page or Folder with Grants of its own ([#132](https://github.com/turtle-wiki/turtle/issues/132)), Guests ([#133](https://github.com/turtle-wiki/turtle/issues/133)), Share Links ([#134](https://github.com/turtle-wiki/turtle/issues/134)), Confluence imports linked both ways ([#151](https://github.com/turtle-wiki/turtle/issues/151)) and a Page's Markdown for AI assistants ([#155](https://github.com/turtle-wiki/turtle/issues/155)). See the [notes](https://github.com/turtle-wiki/turtle/releases/tag/v0.4.0).
- **[0.5](https://github.com/turtle-wiki/turtle/milestone/5): Larger teams.** Turtle fits an organisation's sign-in and language: Groups as recipients of Grants ([#135](https://github.com/turtle-wiki/turtle/issues/135)), filled from the Identity Provider if wished ([#178](https://github.com/turtle-wiki/turtle/issues/178)), OIDC sign-in ([#136](https://github.com/turtle-wiki/turtle/issues/136)), a German interface ([#84](https://github.com/turtle-wiki/turtle/issues/84)) with emails and refusals in a person's language ([#176](https://github.com/turtle-wiki/turtle/issues/176)), and handing over a deactivated Member's Personal Area ([#40](https://github.com/turtle-wiki/turtle/issues/40)). See the [notes](https://github.com/turtle-wiki/turtle/releases/tag/v0.5.0).
- **[0.6](https://github.com/turtle-wiki/turtle/milestone/6): Working together.** Pages talk to each other and to the people writing them: Comments, inline and at the end of a Page, with mails, editing and a place in the Export ([#137](https://github.com/turtle-wiki/turtle/issues/137)), Backlinks ([#138](https://github.com/turtle-wiki/turtle/issues/138)), Templates with a default per Area and placeholders ([#139](https://github.com/turtle-wiki/turtle/issues/139)), the command palette, a leading `>` in the search ([#140](https://github.com/turtle-wiki/turtle/issues/140)), and stopping a Member's Tokens when the Identity Provider disables them ([#179](https://github.com/turtle-wiki/turtle/issues/179)). See the [notes](https://github.com/turtle-wiki/turtle/releases/tag/v0.6.0).
- **[0.7](https://github.com/turtle-wiki/turtle/milestone/7): Finding things.** Search understands Tags, titles, exact phrases, exclusions, alternatives and Areas ([#227](https://github.com/turtle-wiki/turtle/issues/227)), every Page has a find bar that also replaces text ([#228](https://github.com/turtle-wiki/turtle/issues/228)), a PDF can leave out a Page's Subpages ([#235](https://github.com/turtle-wiki/turtle/issues/235)), and the demo opens with guides to what is new ([#233](https://github.com/turtle-wiki/turtle/issues/233)). See the [notes](https://github.com/turtle-wiki/turtle/releases/tag/v0.7.0).
- **[0.8](https://github.com/turtle-wiki/turtle/milestone/8): Stable and operable.** No new features: Turtle is measured, watched and recoverable. How much memory it needs and where it goes, with a PDF and a ZIP Export that no longer hold on to it ([#231](https://github.com/turtle-wiki/turtle/issues/231), [#282](https://github.com/turtle-wiki/turtle/issues/282), [#283](https://github.com/turtle-wiki/turtle/issues/283)), a health check for monitoring ([#256](https://github.com/turtle-wiki/turtle/issues/256)), a way back in from the server when no Admin can sign in ([#257](https://github.com/turtle-wiki/turtle/issues/257)), a Content Security Policy for the web app ([#280](https://github.com/turtle-wiki/turtle/issues/280)), a password reset that also ends the person's Tokens and connected apps ([#287](https://github.com/turtle-wiki/turtle/issues/287)), every update from 0.6 on tested against real data directories ([#142](https://github.com/turtle-wiki/turtle/issues/142)), and a backup of a running Turtle, with the database kept before an update ([#143](https://github.com/turtle-wiki/turtle/issues/143)). See the [notes](https://github.com/turtle-wiki/turtle/releases/tag/v0.8.0).
- **[0.9](https://github.com/turtle-wiki/turtle/milestone/9): Settings in order.** No new features: every setting audited and sorted, so it is found where it is looked for and explains what it is for ([#259](https://github.com/turtle-wiki/turtle/issues/259)). One Settings screen with sections for You and for the Workspace ([#260](https://github.com/turtle-wiki/turtle/issues/260)), connecting AI as one place that explains itself ([#261](https://github.com/turtle-wiki/turtle/issues/261)), one place for an Area's settings ([#262](https://github.com/turtle-wiki/turtle/issues/262)), and the password gaps the security review found closed: changing one's password with a mail when it changes ([#279](https://github.com/turtle-wiki/turtle/issues/279)), common and breached passwords refused ([#296](https://github.com/turtle-wiki/turtle/issues/296)), and a button that shows what was typed and a strength meter ([#297](https://github.com/turtle-wiki/turtle/issues/297), [#298](https://github.com/turtle-wiki/turtle/issues/298)). See the [notes](https://github.com/turtle-wiki/turtle/releases/tag/v0.9.0).
- **[0.10](https://github.com/turtle-wiki/turtle/milestone/11): Everyday use.** What was in the way when working in Turtle every day, in the sidebar and on the Page: an Area that opens folded and keeps what was unfolded ([#319](https://github.com/turtle-wiki/turtle/issues/319)), several Areas open at once with Pages dragged between them ([#320](https://github.com/turtle-wiki/turtle/issues/320)), a sidebar whose width can be dragged ([#316](https://github.com/turtle-wiki/turtle/issues/316)), renaming a Page by clicking its title ([#317](https://github.com/turtle-wiki/turtle/issues/317)) and duplicating a Page ([#318](https://github.com/turtle-wiki/turtle/issues/318)). Four features planned for 1.1 came forward: more search filters ([#238](https://github.com/turtle-wiki/turtle/issues/238)), replacing across Pages after listing every match ([#239](https://github.com/turtle-wiki/turtle/issues/239)), an icon and a colour for each Area ([#230](https://github.com/turtle-wiki/turtle/issues/230)), and a daily backup to a Git repository ([#229](https://github.com/turtle-wiki/turtle/issues/229)). See the [notes](https://github.com/turtle-wiki/turtle/releases/tag/v0.10.0).

## Next: one milestone per Release

Each milestone below is one Release. Until 1.0, the data format and the API may change between them; Turtle brings an existing data directory up to date when it starts. What Turtle needs most now is not more features but people outside the project who try it, in the setups under [Help wanted](#help-wanted). So 0.11 brings one feature, which helps people decide whether to move to Turtle, and 1.0 brings none: it promises what has been tried, and comes only once Turtle has been tried in those setups.

- **[0.11](https://github.com/turtle-wiki/turtle/milestone/12): See before you move.** One feature, for people who are thinking about leaving Confluence.
  - Check a Confluence export in the web app before importing it, and see what would come across ([#351](https://github.com/turtle-wiki/turtle/issues/351))
- **[1.0](https://github.com/turtle-wiki/turtle/milestone/2): Something to rely on.** No new features, but promises, made once Turtle has been tried outside the project.
  - The data format and the API stay compatible within 1.x ([#141](https://github.com/turtle-wiki/turtle/issues/141))
  - A security review of our own, checked against OWASP ASVS level 1, is done ([#258](https://github.com/turtle-wiki/turtle/issues/258))
- **[1.1](https://github.com/turtle-wiki/turtle/milestone/10): Making it yours, further.** Two of the features 0.10 brought in a first version go further.
  - A mail to the Workspace Admins when a backup to Git fails ([#335](https://github.com/turtle-wiki/turtle/issues/335))
  - An Area's icon and colour also in search results, the command palette, Share Link pages and the PDF ([#330](https://github.com/turtle-wiki/turtle/issues/330))

An outside security review ([#144](https://github.com/turtle-wiki/turtle/issues/144)) follows once it is funded. It blocks no Release.

## Later, when someone needs it

These are in no milestone. If you need one, say so in a comment on its issue; that is what brings it back into one.

- Undo a whole Replace across Pages at once ([#327](https://github.com/turtle-wiki/turtle/issues/327))
- Backup to Git with an SSH deploy key ([#332](https://github.com/turtle-wiki/turtle/issues/332))
- Backup of a Personal Area to its Member's own Git repository ([#333](https://github.com/turtle-wiki/turtle/issues/333))
- A choice whether a backup to Git holds the Attachments, or uses Git LFS ([#334](https://github.com/turtle-wiki/turtle/issues/334))
- More than one Backup Target, other kinds than Git and a chosen time of day ([#336](https://github.com/turtle-wiki/turtle/issues/336))

## Help wanted

Much of what Turtle needs next is trying it in setups the maintainer does not have: Identity Providers such as Keycloak or Authentik, reverse proxies, small machines, real Confluence spaces. Those issues are labelled [`testing`](https://github.com/turtle-wiki/turtle/labels/testing) and need no code. Smaller code and translation tasks are labelled [`good first issue`](https://github.com/turtle-wiki/turtle/labels/good%20first%20issue). Everything open to contributors is under [`help wanted`](https://github.com/turtle-wiki/turtle/labels/help%20wanted).

## Never

- **No paid edition.** Every feature is in this repository under AGPL-3.0, with no enterprise edition and no CLA ([ADR-0003](docs/adr/0003-agpl-without-open-core.md)).
- **Nothing the editor cannot express as Markdown.** A Page holds only what survives export to Markdown and import back ([ADR-0006](docs/adr/0006-editor-is-limited-to-what-markdown-can-express.md)).

These two hold beside the list [Never](docs/mvp.md#never) in `docs/mvp.md`, which names the features Turtle leaves out.

To suggest something, open a [feature request](https://github.com/turtle-wiki/turtle/issues/new?template=feature_request.yml).
