# Turtle

Turtle is an open-source, self-hosted knowledge base where humans and agents write documentation together in real time.

## Language

Each term names its German term beside it, which the German interface uses for it and for nothing else. An _Avoid_ list holds for English texts and for code; in German texts the German term is the one to use, even where it is in that list.

### Structure

**Workspace**:
The single organisation an installation serves; everything else lives inside it.
_Avoid_: Tenant, Mandant, organisation, instance
_German_: Workspace

**Demo**:
A Turtle its settings declare a demo: every screen says so and how often the hosting resets it. Its demo Member is a Member without Workspace Admin whose email address and password the settings name and Turtle shows to everyone, so anyone can sign in as them.
_Avoid_: Sandbox, trial, playground
_German_: Demo

**Public Turtle**:
A Turtle its settings declare public: anyone can read every Area but the Personal Areas without an account, and search engines may find it, while writing still needs signing in. It also offers an index of its Pages to LLMs as `llms.txt`. Every screen tells signed-in people so. Whether something is public is decided by which Turtle it is in, never Area by Area.
_Avoid_: Published wiki, open Turtle, public mode
_German_: Öffentliches Turtle

**Area**:
A top-level container in the Workspace that holds one tree of Pages and Folders and is the unit permissions are granted on.
Beside its name it shows its mark: the first letter of the name in a colour Turtle derives from the Area, unless an Admin of the Area chose an icon and a colour from Turtle's palettes; a Personal Area shows a person.
_Avoid_: Space, Bereich, project, wiki
_German_: Bereich

**Personal Area**:
The Area that belongs to one Member alone: only that Member sees it, and nothing in it can be granted or shared; to share something, the Member moves it to another Area. Once the Member is deactivated, a Workspace Admin can hand it over: everything in it, as a whole and unseen, moves into a new Folder named after the Member in an Area the Workspace Admin chooses, and the Personal Area is left empty.
_Avoid_: Private space, inbox, drafts, home
_German_: Persönlicher Bereich

**Area settings**:
The one screen where an Admin of an Area sees and changes how it is set up: its name and mark, the Template its new Pages start from, who has access, its Share Links, its imports with their undo, and, set apart at the end, deleting it. It is reached from the Area's menu and from the command palette. A Personal Area's holds only the Template and the imports; whoever is not Admin of the Area has none and finds its imports in the Area's menu.
_Avoid_: Area options, Area preferences, Area properties
_German_: Bereichseinstellungen

**Page**:
A document with content, placed in the tree of an Area; it may have Pages and Folders beneath it. Whoever may read a Page can also read it as a Markdown file, at its address with `.md` appended, to hand it to an LLM.
_Avoid_: Site, Seite, document, article
_German_: Seite

**Quick Note**:
A Page a Member writes straight from the start screen, without first finding a place for it; it lands at the top of their Personal Area unless they pick another Area they may write in, can be moved afterwards, and stays known as that Member's Quick Note wherever it sits.
_Avoid_: Note, draft, scratch, memo
_German_: Schnellnotiz

**Template**:
A Page marked as a starting point for new Pages, for its own Area or for the whole Workspace. Someone creating a Page may start from a Template they can read: the new Page begins as a copy of its content, Attachments and Tags, and owes it nothing afterwards. A Template stays an ordinary Page, written, versioned, moved and trashed like any other; only a Workspace Admin makes one for the whole Workspace, and one in a Personal Area is for that Area only. An Export says which of its Pages are Templates, and an import marks them again. An Admin of an Area may choose one of the Templates offered there as its default Template: where the web app asks what a new Page there starts from, it is chosen to begin with, and the person may pick an empty Page or another Template instead. A Page created without being asked, as from the command palette or by an Agent, starts empty.
_Avoid_: Blueprint, boilerplate, preset, Vorlage
_German_: Vorlage

**Placeholder**:
A mark in the content of a Template that is filled in when a Page is made from it: today's date, written out in the language of whoever creates the Page, or their name, as plain text. It is written as the directive `:placeholder[Today's date]{fill=date}` or `:placeholder[Your name]{fill=creator}` and shows in the Template as a locked piece with its label, which can be moved and deleted. A Page made any other way keeps its placeholders, and one whose `fill` Turtle does not know is never filled in.
_Avoid_: Merge field, template variable, Platzhalter
_German_: Platzhalter

**Folder**:
A container in the tree of an Area that groups Pages and other Folders and has no content of its own.
_Avoid_: Ordner, directory
_German_: Ordner

**Entry**:
A Page or Folder as it sits in the tree of an Area, among its siblings.
_Avoid_: Node, item, element
_German_: Eintrag

**Subtree**:
A Page or Folder together with everything beneath it in the tree.
_Avoid_: Subsite, Subbereich, sub-area, branch
_German_: Teilbaum

**Subpages**:
The Pages and Folders beneath a Page, the rest of its Subtree; a PDF Export of a Page may leave them out.
_Avoid_: Child pages, Kindseiten
_German_: Unterseiten

**Section**:
A heading of a Page with everything after it up to the next heading of the same or a higher level.
_Avoid_: Chapter, block, Abschnitt
_German_: Abschnitt

**Task list**:
A list in a Page's content whose items each have a checkbox that anyone who can write the Page checks or unchecks. In Markdown its items start with `[ ]` or `[x]`.
_Avoid_: Checklist, to-do list, todo
_German_: Aufgabenliste

**Callout**:
A highlighted passage in a Page's content of one of four kinds: note, tip, warning or danger. In Markdown it is a quote whose first line is the kind's marker alone, such as `[!NOTE]`.
_Avoid_: Admonition, alert, info box, panel
_German_: Hinweisbox (Hinweis, Tipp, Warnung, Gefahr)

**Directive**:
A piece of a Page's content written in Markdown as `:name[text]{key=value}` in running text or as a block from `:::name{key=value}` to `:::`. Turtle's own have bare names, such as `status`; anyone else's carry a namespace, such as `acme.board`. One Turtle does not know is kept exactly as written and shown as a locked placeholder, "Unknown element: <name>", that can be moved and deleted but not edited.
_Avoid_: Shortcode, macro, extension
_German_: Direktive

**Status**:
A short coloured marker in the running text of a Page's content, holding any text in one of six colours: grey, blue, green, yellow, red or purple.
_Avoid_: Chip, badge, lozenge, label
_German_: Status

**Table**:
Rows of cells in a Page's content, the first row being the header; a cell holds text with formatting and links but no other blocks, and cells are never merged. In Markdown it is a table as GitHub writes them, with a `|` inside a cell written `\|`.
_Avoid_: Grid, spreadsheet, matrix
_German_: Tabelle

**Attachment**:
An image or file that belongs to a Page.
_Avoid_: Upload (that is a ZIP sent ahead of an import), asset, media
_German_: Anhang

**Export**:
An Area or Subtree as a ZIP of Markdown files that is readable without Turtle: directories mirror the tree, every Page and Folder is a file named after its title with what an import needs as frontmatter, a Page's Attachments sit in its directory apart from its Pages, and Page links between its files are relative paths.
_Avoid_: Download, dump
_German_: Export

**Import**:
Pages, Folders and Attachments brought into an Area, or beneath a Page or Folder, from a ZIP: an Export, any folder of Markdown files, whose relative links become Page links, or a Confluence space exported as CSV or XML. What cannot come across is reported file by file, and the rest comes in. An import from Confluence also reports how much of the space came across: each kind of Confluence content found, whether it comes across exactly, approximately, as a placeholder naming it or not at all, and what the space holds that is not imported, such as comments and page history; this report can be had before importing, without importing, which the web app calls checking a space: it creates nothing, and the same ZIP can be imported from its result. A file larger than the Turtle accepts is reported, before anything is created when the import is from Confluence. The ZIP is sent with the import, in base64, or as an Upload ahead of it, which the web app always does. An import can also be started and then followed while it runs, as it reads the ZIP, creates the Pages and Folders, writes their content and, from Confluence, links earlier imports to it, by whoever started it. Turtle keeps each import with the Pages and Folders it created, so it can be looked at later and undone: undoing an import moves what it created to the Trash, from where each can be restored. An import from Confluence writes its report as a Page beside what it imported, the Import report, listing the Pages to check; an import from Markdown writes one too when something did not come across, listing the files that did not, the files in the ZIP it left out, and the Pages with links that lead nowhere or HTML kept as text. The report stays when the import is undone, marked as undone. An import from Confluence also remembers which space and page each Page came from, for as long as the Page exists. A link to a page that was imported before becomes a Page link. A link to a page that was not imported leads to it in Confluence, if whoever imports gave the address of their Confluence, and otherwise keeps only its text. A later import from Confluence links earlier imports to itself: in the Pages that earlier imports from Confluence created and whoever imports may change, it turns each link to Confluence that names a page it brought in into a Page link, one Version per Page, and its Import report says how many. So spaces that link to each other end up linked both ways, whichever is imported first.
_Avoid_: Upload (that is a ZIP sent ahead of an import), ingest
_German_: Import

**Upload**:
A ZIP sent to Turtle as a file ahead of the import that reads it, so that a large one is read from disk and never held in memory. It belongs to whoever sent it: only they can import it. Each person has one at a time, and a newer one takes the place of the last. An import uses it up, a report had before importing leaves it, and one nobody imports is removed after an hour.
_Avoid_: Staged file, pending import
_German_: Upload

**PDF Export**:
An Area, Subtree or Page typeset as one PDF for reading and handing on: a cover, a table of contents with page numbers, the Pages as chapters in tree order and the Folders as groups, laid out by a PDF Style. Unlike an Export it is not read back by an import.
_Avoid_: Print, PDF download, report
_German_: PDF-Export

**PDF Style**:
A named look for PDF Exports, shared across the Workspace and managed by Workspace Admins: a logo, colours, fonts, sizes, whether there is a cover and a table of contents, a footer text and the language of the PDF's fixed labels. It fills in fixed fields of one layout and holds no code; exactly one PDF Style is the default.
_Avoid_: Template (that is a Page to start Pages from), theme, layout, Vorlage (that is a Template)
_German_: PDF-Stil

**Uploaded font**:
A TTF or OTF file holding one style of one font family, such as a corporate font's bold, that a Workspace Admin uploads so every PDF Style can use the family besides those built into Turtle. It belongs to the Workspace, not to a PDF Style; the last file of a family a PDF Style uses cannot be deleted.
_Avoid_: Custom font, Schriftart
_German_: Hochgeladene Schrift

**Version**:
A recorded state of a Page with its authors, the people whose changes arrived since the previous Version; it can be compared with other Versions and restored.
_Avoid_: Revision, snapshot, history entry
_German_: Version

**Release**:
A numbered, published state of Turtle itself, such as 0.2.0, with its release notes.
_Avoid_: Version (that is a Page's), build
_German_: Release

**Backup**:
Everything an installation keeps, as of one moment, written by `turtle backup` as a data directory of its own; starting Turtle on a copy of it restores it. An Export is not one: it holds only what the person exporting may read, without Versions, Members or Tokens.
_Avoid_: Snapshot, dump
_German_: Backup

**Backup Target**:
A place outside Turtle where it writes the Export of every Area but the Personal Areas by itself, once a day and when a Workspace Admin asks; for now one Git repository per Workspace, reached over HTTPS with an access token. Each run replaces what the branch holds with one directory per Area and commits only when something changed, so the repository's history stands in for Versions. Unlike a Backup it holds no Versions, Comments, Members or Tokens, and it is read back by importing an Area's directory.
_Avoid_: Backup destination, Git sync
_German_: Backup-Ziel

**Trash**:
Where deleted Pages, Folders and Areas are kept for 30 days so they can be brought back. Every Area has its own Trash for its Pages and Folders; a deleted Area is out of reach of its own Admins, so only a Workspace Admin brings it back.
_Avoid_: Recycle bin, archive, Papierkorb
_German_: Papierkorb

**Tag**:
A free-form label on a Page, shared across the whole Workspace; it ignores upper and lower case and exists as long as one Page carries it.
_Avoid_: Label, category, keyword
_German_: Tag

**Page link**:
A link in a Page's content to another Page by its ID, shown with that Page's current title so renaming or moving it never breaks the link, and shown without title to someone who may not read it. In Markdown it is a link to the address `turtle:` followed by the Page's ID.
_Avoid_: Internal link, wiki link, reference
_German_: Seitenlink

**Backlink**:
A Page whose content, or a Comment on it, holds a Page link to another Page, as that other Page lists it under "Linked from", so a reader can follow a subject both ways. Only Pages the reader may read are listed, none in the Trash, and a Page link in a code block does not make one, nor one in a resolved Thread or a deleted Comment. A Page that links only in a Comment is listed as such.
_Avoid_: Incoming link, inbound link, reverse link, referrer
_German_: Rückverweis

**Mention**:
A reference in a Page's content or in a Comment to a Member or Guest by their ID, shown with their current picture and name and leading to their Profile; an Agent cannot be mentioned. A Mention in a Comment reaches the person, by mail when Turtle sends mail and they have not turned the mails about Comments off, and on their start screen; one in a Page's content notifies nobody.
_Avoid_: User tag, user badge, @-link
_German_: Erwähnung

**Comment**:
Running text about a Page, written by anyone who can read it, a person or an Agent, and shown after the Page's content. A Comment is not content: it is in no Markdown or Version of the Page, in an Export only when that is asked for, and nobody reading without an account sees it. Its author can change its text afterwards; it then shows that it was edited, and its earlier text is kept nowhere. A Comment an import brought in keeps its author's name and belongs to nobody, unless an Admin of the Area imported it and an account has its author's ID.
_Avoid_: Remark, annotation, note
_German_: Kommentar

**Thread**:
A Comment and the replies to it, one level deep. A Thread is resolved once what it raised is settled, and reopened by a reply.
_Avoid_: Discussion, conversation
_German_: Unterhaltung

**Passage**:
Text of a Page that a Thread is about, chosen by selecting it or, for an Agent, by quoting it. It is not content: the Page holds no trace of it, so someone who can only read the Page can comment on one. It keeps to its text while the Page is edited; once all of its text is deleted, the Thread stays with the text it quoted, no longer in the Page.
_Avoid_: Excerpt, quotation
_German_: Stelle

### People and agents

**Member**:
A person who belongs to the organisation and has an account in the Workspace, and with it a Personal Area.
_Avoid_: User, account, Nutzer
_German_: Mitglied

**Guest**:
An outside person with an account who is invited to specific Areas or Subtrees, can hold Read or Write but never Admin, and is not counted among "all Members". An Admin of the Area or Subtree invites them by email address; they have no Personal Area and cannot create Areas. A Workspace Admin can turn a Guest into a Member, never the other way round.
_Avoid_: External user, collaborator, visitor
_German_: Gast

**Identity Provider**:
The organisation's own sign-in service, such as Microsoft Entra ID, Google, Keycloak or Authentik, that people may sign in to Turtle through over OpenID Connect once whoever runs Turtle has set it up; a Workspace has at most one. It only answers who someone is: Turtle keeps its own accounts, sessions and Tokens, links an account to the provider's identifier for the person rather than to an email address, and lets someone new in only with an invitation or an address in an email domain a Workspace Admin allowed. A Workspace Admin can then turn off password sign-in for Members, so they sign in only through it, while Guests keep their passwords, and can make Members' Tokens need a recent sign-in through it. A Demo offers none.
_Avoid_: SSO provider, IdP, login provider, identity server
_German_: Identitätsanbieter

**Profile**:
What Turtle shows others about a Member or Guest: their picture, name and email, and whether they are a Guest or a Workspace Admin. Only the person sets their picture, and a Workspace Admin may remove it; without one, their initials stand in. A Member sees everyone's Profile, a Guest only the Profiles of people who can reach an Area or Subtree the Guest can reach.
_Avoid_: Account page, user page, About me
_German_: Profil

**Workspace Admin**:
A Member who manages the other Members and the Guests and can see every Area except the Personal Areas of other Members, deactivated ones included; a deactivated Member's Personal Area they can only hand over. A Guest is never one.
_Avoid_: Superuser, owner, root
_German_: Workspace-Admin

**Agent**:
A non-human participant that reads and writes through the same permissions as a person and is always recognisable as non-human. It is either a standalone Agent or an Agent acting for a person.
_Avoid_: Bot, service account, integration
_German_: Agent

**Standalone Agent**:
An Agent with its own name and Tokens, created by a Workspace Admin, that holds only the Roles given to it by name; a Grant to all Members does not include it.
_Avoid_: Service account, bot user
_German_: Eigenständiger Agent

**Agent acting for a person**:
An Agent that acts as a Member or Guest through one of their Tokens, with no identity of its own, and is named after that Token.
_Avoid_: Personal agent, delegate
_German_: Agent im Auftrag einer Person

**Token**:
A credential that lets an Agent act, either as the Member or Guest who owns it or as a standalone Agent, and never with more access than its owner has. Its owner creates one by hand, or an app creates one through OAuth once its owner allows it, named after the app; the app then holds only short-lived access tokens for it. The part "Connected apps" of their AI and apps page in Settings lists a person's Tokens of both kinds as apps, and disconnecting one there revokes its Token; a Workspace Admin sees those of every Member under AI and apps of the Workspace. Setting a new password through a password reset link revokes every Token its owner has, of both kinds, since whoever knew the old password may have made them. Changing the password by giving the current one keeps them, since its owner proved they know it. Where a Workspace Admin has set after how many days without a sign-in through the Identity Provider Tokens stop, the Tokens of a Member who signed in through it longer ago are stopped: refused, but not revoked, and working again once that Member signs in through the provider. In code, a Token made through OAuth is called a connection.
_Avoid_: API key, secret, access key
_German_: Token

**Settings**:
The one screen where the signed-in person changes what concerns them, under **You** (their Profile, language and appearance, notifications, AI and apps), and a Workspace Admin what concerns the whole Workspace, under **Workspace** (Members, signing in, Groups, AI and apps, Agents, Share Links, PDF Styles, Deleted Areas). Each part is a page of it with its own address under `/settings`. An Area's own settings are not in it.
_Avoid_: Preferences, account settings, admin panel, Administration
_German_: Einstellungen (Persönlich, Workspace)

### Permissions

**Grant**:
The assignment of a Role on an Area or a Subtree to a Member, a Guest, an Agent, a Group, or all Members at once.
_Avoid_: Permission entry, ACL entry, share
_German_: Zugriffsrecht

**Group**:
Members put together under a name that is unique in the Workspace, ignoring upper and lower case, so that a Grant can name them all and access follows teams; its Members hold the Role it is given for as long as they are in it. Only a Workspace Admin creates, renames and deletes one and sets who is in it, and every Member sees them all. A Workspace Admin can instead tie a Group to a group at the Identity Provider: who is in it then comes from the provider each time someone signs in through it, and nobody changes it by hand until it is untied. Guests and standalone Agents are never in a Group, a Group holds no Group, and a Group does not count as the Admin an Area must keep.
_Avoid_: User group, role group, security group
_German_: Gruppe

**Inheritance**:
The rule that a Page or Folder takes its Grants from what is above it; breaking it gives that Subtree its own Grants, which start as a copy and then change independently. Only Admins of the Area break or restore it, and restoring drops the Subtree's own Grants. Admins of the Area keep the Admin Role on every Subtree whatever its own Grants say. A Subtree moved to another Area drops its own Grants; one moved within its Area keeps them. Someone with access to only some Subtrees of an Area sees the Area by name with those Subtrees at the top of its tree, and nothing else of it, titles included.
_Avoid_: Cascading, propagation, Vererbung
_German_: Vererbung

**Share Link**:
A public, unguessable address that lets anyone read an Area or Subtree as it is now, without an account, shown either as a navigable site or as one continuous document with a table of contents, between which the reader switches. It shows whatever lies beneath its root at the time except Subtrees with their own Grants, which only a Share Link made on or inside them shows. It follows its root within the Area, and is revoked when its root leaves the Area. Only Admins of the Area make or revoke one; it may carry a label, a password and an expiry date, and search engines never index it. A Workspace Admin can turn Share Links off for the whole Workspace, which keeps them for when they are turned on again. A Personal Area and a Demo have none.
_Avoid_: Public link, external share, publish
_German_: Freigabelink

**Role**:
The level of access someone holds on an Area or Subtree: Read, Write, or Admin, each including the one before it.
_Avoid_: Permission level, access level, Berechtigung
_German_: Rolle (Lesen, Schreiben, Admin)

### Search

**Snippet**:
The passage of a Page's content shown with a search result, with the words that matched highlighted. When only the file name of one of the Page's Attachments matched, that file name.
_Avoid_: Excerpt, preview, summary
_German_: Textausschnitt

**Search syntax**:
What a search query can say besides plain words, all of which must match: `tag:` or `#` for a Tag, `title:` for the title alone, `area:` for an Area by its name, `path:` for the Pages beneath a Folder or Page by its title, `status:` for a Status in the content, `by:` for who wrote the newest Version, `updated:` and `created:` for a day, month or year or before or after one, `has:attachment`, `has:comment` for an open Thread, `is:template`, `linksto:` for the Pages that link to a Page by its title, `"…"` for an exact phrase, `-` or `NOT` to leave out what matches, and `OR` between alternatives. What does not read as any of these is searched as plain words, never refused. The web app shows it only on request, behind a "?" in the search field.
_Avoid_: Query language, search operators, advanced search
_German_: Suchsyntax

**Command palette**:
The search field once a leading `>` is typed into it: instead of finding Pages it lists the commands the person may run where they are, each running one operation or opening a settings screen, and the pages of Settings they may open, as "Settings: Members" and so on.
_Avoid_: Command bar, quick actions, launcher
_German_: Befehlspalette
