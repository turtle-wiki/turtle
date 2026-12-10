# Settings audit

Every setting in Turtle as of 0.8, where it lives, who changes it, and where it goes in 0.9. This page is the plan for three pull requests: one Settings screen with a section for You and one for the Workspace ([#260](https://github.com/turtle-wiki/turtle/issues/260)), connecting AI as one place that explains itself ([#261](https://github.com/turtle-wiki/turtle/issues/261)), and one place for an Area's settings ([#262](https://github.com/turtle-wiki/turtle/issues/262)). It moves settings; it adds none, and removes none.

A setting here is something someone sets once and that keeps acting afterwards: a choice, a switch, who may do what. Actions that are done and over, such as exporting a PDF or creating a Page, are not settings; neither are the choices made in passing with an action, such as the PDF Style picked for one export.

## What each role sees today

- **Someone reading a Public Turtle without an account** has no account menu, only **Sign in**. Nothing is theirs to set. On the sign-in screen they choose a language for that browser.
- **A Guest** opens the menu under their name: Your Profile; Connect AI; Connected apps; Appearance; Language; Mails about Comments (when Turtle sends mail); Sign out. On an Area they are invited to, its `…` menu offers Export as PDF, Export as Markdown, Imports, and Import Markdown and Import from Confluence with Write.
- **A Member** sees what a Guest sees, and creates Areas. In their Personal Area, the `…` menu also offers Template for new Pages…, since they are its Admin.
- **An Admin of an Area** gets, in that Area's `…` menu, after the exports and imports: Share…, Template for new Pages…, then, apart, Rename and Delete Area…. Below the Area's Pages, the Area screen shows **Who has access** (its Grants, inviting Guests) and **Share Links**. The menu of a Page or Folder offers Access… for its own Grants.
- **A Workspace Admin** sees, at the top of the menu under their name, six more entries before Connect AI: Members, Groups, All connected apps, Agents, PDF Styles, Deleted Areas. On the Area screen of an Area they are Admin of, the Share Links section has the switch that turns Share Links off for the whole Workspace. On Connect AI, a part "For Workspace Admins" turns connecting AI off.
- **Whoever runs Turtle** sets the environment variables in [Settings](settings.md); nothing in the app changes them.

What we found, beyond what [#259](https://github.com/turtle-wiki/turtle/issues/259) names:

1. The menu under a person's name mixes nine places to go, two groups of radio choices and a checkbox, with nothing saying which concern only the person and which the whole Workspace.
2. **Connect AI**, **Connected apps** and **All connected apps** describe one thing from three sides, and **Agents** sits between them although it is something else: an account for an automation, not a connection of a person. The switch that turns connecting AI off for everyone is at the bottom of Connect AI, a page that reads as personal.
3. **Signing in** (Identity Provider options) is a part of **Members**, shown only when an Identity Provider is set up. Someone looking for "SSO" or "Tokens need a recent sign-in" does not look under Members.
4. The switch that turns **Share Links** off for the whole Workspace is on the Area screen, and only on an Area the Workspace Admin is Admin of. A Workspace Admin who is Admin of no Area cannot reach it at all.
5. An Area's settings are three dialogs and two sections at the bottom of a list of Pages. Its name, Template for new Pages and Share Links are in different places, and nothing shows at a glance how the Area is set up.
6. **Fonts** are on PDF Styles, under the Styles; that is where they are used, and it stays so.
7. The command palette offers no settings screen: each of its commands runs one operation, and opening a screen runs none.

Screenshots of every screen named here, for each role in English and German, were taken from a seeded Turtle (`scripts/try.sh`) while writing this page; they are not committed. The pull request for this page says how to take them again.

## Inventory

**Who** is who may change it: whoever runs Turtle (Operator), Workspace Admin (WA), Admin of an Area (AA), Member (M), Guest (G). **How often** is a guess: once (at setup), rarely (a few times a year), sometimes (monthly), often (weekly or more).

### Personal

| Setting | What it changes | Where it lives today | Who | How often | Where they would look first |
| --- | --- | --- | --- | --- | --- |
| Profile picture | The picture beside one's name | Own Profile (`/u/<id>`), Choose picture, Replace picture, Remove; operations `set_profile_picture`, `remove_profile_picture` | M, G (WA may remove anyone's, on Members) | once | Profile, or Settings |
| Language | The language of the interface, or "as the browser" | Menu under one's name, Language; command palette "Change the language…"; sign-in screen for that browser; operation `set_language` | M, G | once | Settings, the menu under their name |
| Appearance | Light, dark, or as the system, in this browser only | Menu under one's name, Appearance; kept in the browser, no operation | M, G | once | The menu under their name, Settings |
| Mails about Comments | Whether a Mention or a reply in one's Thread is mailed | Menu under one's name, Mails about Comments, only when Turtle sends mail; operation `set_comment_mails` | M, G | once | Settings ("Notifications") |
| Connecting an AI client | How to connect Claude or another client over OAuth, or with a Token | `/settings/connect-ai`, Connect AI; operation `describe_connecting` | M, G | rarely | Settings, "AI" |
| Connected apps and Tokens | What may act as the person; disconnecting one; creating a Token for a script | `/settings/connected-apps`, Connected apps, with New Token "For developers"; operations `list_tokens`, `create_token`, `revoke_token` | M, G | rarely | Settings, next to Connect AI |

Name and email address are not settings anyone changes in the app: they are given at the invitation. A password is changed on the Password page by giving the current one (#279), or set again through a reset link (the sign-in screen, or one a Workspace Admin creates on Members).

### Workspace

| Setting | What it changes | Where it lives today | Who | How often | Where they would look first |
| --- | --- | --- | --- | --- | --- |
| Invitations | Who may join as a Member | `/settings/members`, Invite a person; command palette "Invite a person"; operation `invite_member` | WA | sometimes | Settings, Members |
| Workspace Admin | Who else manages the Workspace | `/settings/members`, Make / Remove Workspace Admin; `set_workspace_admin` | WA | rarely | Members |
| Guest to Member | A Guest becomes a Member | `/settings/members`, Make Member; `make_member` | WA | rarely | Members |
| Deactivating | A person can no longer sign in | `/settings/members`, Deactivate; `deactivate_member` | WA | sometimes | Members |
| Password reset link | A link for someone who cannot sign in | `/settings/members`; `create_password_reset` | WA | sometimes | Members |
| Handing over a Personal Area | A deactivated Member's Pages go to an Area | `/settings/members`, Hand over Personal Area…; `hand_over_personal_area` | WA | rarely | Members |
| Removing a Profile picture | Takes down someone's picture | `/settings/members`; `remove_profile_picture` | WA | rarely | Members |
| Password sign-in for Members | Members sign in only through the Identity Provider | `/settings/members`, part Signing in, only with an Identity Provider; `set_member_password_sign_in` | WA | once | Settings, "Signing in" or "Security" |
| Email domains that may join | Who may join through the Identity Provider without an invitation | `/settings/members`, part Signing in; `set_allowed_email_domains` | WA | once | Signing in |
| Tokens need a recent sign-in | Tokens stop after so many days without a sign-in through the Identity Provider | `/settings/members`, part Signing in; `set_tokens_need_sign_in` | WA | once | Signing in, or AI and apps |
| Groups | Teams that get a Role at once; tying one to an Identity Provider group | `/settings/groups`, Groups; command palette "Create Group"; `create_group`, `rename_group`, `delete_group`, `add_group_member`, `remove_group_member`, `tie_group` | WA | sometimes | Settings, next to Members |
| Standalone Agents | Accounts for automations, with their Tokens | `/settings/agents`, Agents; `create_agent`, `rename_agent`, `deactivate_agent`, `create_token`, `revoke_token` | WA | rarely | Settings, near AI |
| Every connected app | What acts as any Member; disconnecting it | `/settings/all-connected-apps`, All connected apps; `list_members_tokens`, `revoke_token` | WA | rarely | Settings, AI and apps |
| Connecting AI on or off | Whether anyone may connect an AI client over OAuth | `/settings/connect-ai`, part For Workspace Admins; `set_connecting_ai` | WA | once | Settings, AI and apps of the Workspace |
| Share Links on or off | Whether any Share Link works | Area screen, Share Links section, only on an Area the WA is Admin of; `set_share_links` | WA | rarely | Settings, Workspace |
| PDF Styles | How exported PDFs look; the default one | `/settings/pdf-styles`, PDF Styles; `create_pdf_style`, `update_pdf_style`, `delete_pdf_style`, `set_pdf_style_logo`, `remove_pdf_style_logo`, `set_default_pdf_style` | WA | rarely | Settings, PDF Styles |
| Uploaded fonts | Fonts a PDF Style may use | `/settings/pdf-styles`, Fonts; `upload_font`, `delete_font` | WA | rarely | PDF Styles |
| Deleted Areas | Restoring an Area within 30 days | `/settings/deleted-areas`, Deleted Areas; `restore_area` | WA | rarely | Settings, or the Trash |
| Workspace Templates | Pages every Area may start a Page from | A Page's menu, Make a Template of the whole Workspace; `set_template` | WA | sometimes | The Page; stays there |

### An Area

| Setting | What it changes | Where it lives today | Who | How often | Where they would look first |
| --- | --- | --- | --- | --- | --- |
| Name | The Area's name | `…` menu, Rename; command palette "Rename…"; `rename_area` | AA (never a Personal Area) | rarely | Area settings |
| Who has access | Grants to Members, Guests, Groups, Agents, all Members; inviting a Guest | Area screen, section Who has access below the Pages; `set_grant`, `remove_grant`, `invite_guest`, `withdraw_guest_invitation` | AA | sometimes | Area settings, or a Share button |
| Share Links | Every Share Link of the Area: label, password, expiry, revoking | Area screen, section Share Links; `…` menu, Share… for a new one; `create_share_link`, `revoke_share_link` | AA (no Personal Area, no Demo) | sometimes | Share |
| Template for new Pages | The Template a new Page in the Area starts from | `…` menu, Template for new Pages…; `set_default_template` | AA, a Member in their Personal Area | rarely | Area settings |
| Imports | Every import into the Area, its report, undoing it | `…` menu, Imports; `undo_import` | anyone who reads it sees them; undoing needs Write on all it created | rarely | Area settings, or near Import |
| Deleting | The Area goes, restorable for 30 days | `…` menu, Delete Area…; `delete_area` | AA | rarely | Area settings, at the end |
| Templates of the Area | Which Pages are Templates | A Page's menu, Make a Template of this Area; `set_template` | Write | sometimes | The Page; stays there |
| Grants of a Subtree | Breaking or restoring Inheritance | A Page's or Folder's menu, Access…; `break_inheritance`, `restore_inheritance` | AA, Admin of the Subtree | sometimes | The Page or Folder; stays there |

### Whoever runs Turtle

Every environment variable in [Settings](settings.md): `TURTLE_DATA`, `TURTLE_HOST`, `TURTLE_PORT`, `TURTLE_MAX_ATTACHMENT_MB`, `TURTLE_MAX_IMPORT_MB`, `TURTLE_PUBLIC_URL`, `TURTLE_CLIENT_ADDRESS_HEADER`, `TURTLE_SMTP_URL`, `TURTLE_MAIL_FROM`, `TURTLE_DEMO_EMAIL`, `TURTLE_DEMO_PASSWORD`, `TURTLE_DEMO_RESET_HOURS`, `TURTLE_PUBLIC`, the `TURTLE_OIDC_*` options and `TURTLE_LOG_SAVES`. They are set once, when Turtle is installed, by someone who may not use Turtle at all; they look in the documentation, not in the app. They stay environment variables. Where the app depends on one, the page it shows on says so in a sentence, as Connect AI does today without `TURTLE_PUBLIC_URL`: the Signing in page without an Identity Provider, the Notifications page without mail, and the Workspace page about Share Links in a Demo, which has none (`TURTLE_DEMO_EMAIL`).

## How others group them

The sites of Outline, BookStack, Notion and Confluence could not be reached from the container this page was written in, so this section is written from general knowledge of the products as of 2026, not from their current documentation.

- **Outline** has one Settings screen with a sidebar in two groups: **Account** (Profile, Preferences, Notifications, API and apps) and **Workspace** (Details, Members, Groups, Security, Authentication, Shared links, Templates, Import, Export, Integrations), the second only for admins. A collection's settings are a dialog from its menu, with its permissions in a separate one.
- **BookStack** separates **My Account** (profile, preferences, notifications, access and security with API tokens) from the admin-only **Settings** (customisation, features and security, registration, maintenance), with **Users**, **Roles** and **Webhooks** beside it. A shelf's or book's permissions are an action on the item itself.
- **Notion** has a single **Settings** window with **Account** (my account, preferences, notifications, connections) above **Workspace** (general, people, teamspaces, security, identity, connections, import). A teamspace has its own **Teamspace settings** from its `…` menu, with tabs for general, members and permissions.
- **Confluence** keeps personal **Settings** (profile, notifications, preferences) apart from site **Administration** behind a gear for admins. A space has one **Space settings** page, with sections such as general, permissions, look and feel and integrations, separate from the space's actions.

What they share, and Turtle follows: one Settings screen for the person and the workspace, with the person's part first and the workspace's part shown only to admins; the connections of a person next to their own preferences, and the overview of everyone's connections with the workspace; one settings page per space, reached from the space, apart from its actions.

## Target structure

### The menu under a person's name (#260)

Your Profile, **Settings**, Appearance, Sign out, and the Release number as today. Appearance stays in the menu as well, since it is switched often and with a look at the result; Language, Mails about Comments and the rest move to Settings.

### Settings (#260, #261)

One screen at `/settings` with its own navigation in two sections. On a wide screen the navigation is a column beside the page; on a narrow one `/settings` is the list of pages and each leads on. `/settings` itself opens the first page of the list on a wide screen. Each page starts with one sentence on what it is for.

**You** (everyone signed in):

| Page | Address | Holds | From |
| --- | --- | --- | --- |
| Profile | `/u/<id>` | Profile picture, as today | The entry leads to one's own Profile, so the picture is set in one place |
| Language and appearance | `/settings/you/language` | Language, Appearance | Menu under one's name |
| Notifications | `/settings/you/notifications` | Mails about Comments; without mail, a sentence that Turtle sends none | Menu under one's name |
| Password | `/settings/you/password` | Changing one's password by giving the current one; listed only for someone who signs in with a password | New (#279) |
| AI and apps | `/settings/you/ai-and-apps` | At the top, connecting an AI client, step by step; below, what is connected, each with Disconnect; then a part "Tokens for developers" with New Token | `/settings/connect-ai` and `/settings/connected-apps` (#261) |

**Workspace** (Workspace Admins only; the heading and its pages are not shown to anyone else, and their addresses say only a Workspace Admin may see them):

| Page | Address | Holds | From |
| --- | --- | --- | --- |
| Members | `/settings/workspace/members` | Invitations and everything about Members and Guests, as today, without Signing in | `/settings/members` |
| Signing in | `/settings/workspace/signing-in` | Password sign-in for Members, Email domains that may join, Tokens need a recent sign-in; without an Identity Provider, a sentence that whoever runs Turtle sets one up, linking the documentation | The part Signing in of Members |
| Groups | `/settings/workspace/groups` | As today | `/settings/groups` |
| AI and apps | `/settings/workspace/ai-and-apps` | Connecting AI on or off; every connected app of every Member, with Disconnect | `/settings/all-connected-apps` and the part For Workspace Admins of Connect AI (#261) |
| Agents | `/settings/workspace/agents` | Standalone Agents and their Tokens, starting with one sentence that an Agent is an account of its own for an automation, not a connection of a person | `/settings/agents` |
| Share Links | `/settings/workspace/share-links` | Share Links on or off for the Workspace | The Share Links section of the Area screen |
| PDF Styles | `/settings/workspace/pdf-styles` | PDF Styles, the default one, and Fonts, as today | `/settings/pdf-styles` |
| Deleted Areas | `/settings/workspace/deleted-areas` | As today | `/settings/deleted-areas` |

Agents is next to AI and apps, with the sentence that sets them apart, so someone looking for one finds the other and learns the difference. Members, Signing in and Groups come first, since they are what a Workspace Admin sets up first.

### An Area's settings (#262)

One page at `/a/<id>/<name>/settings`, **Area settings**, for Admins of the Area, reached from one entry **Area settings** in the Area's `…` menu. In order:

1. **Name**, with Rename.
2. **Template for new Pages**.
3. **Who has access**: its Grants, Groups and Guests, as the section on the Area screen today.
4. **Share Links**: every Share Link of the Area, and creating one. When Share Links are off for the Workspace it says so, and a Workspace Admin gets a link to Settings → Share Links. In a Demo, which has no Share Links, the section is left out.
5. **Imports**, with their reports and undo.
6. Set apart at the end: **Delete Area**.

The `…` menu of the Area keeps actions only: Export as PDF, Export as Markdown, Import Markdown, Import from Confluence…, Share…, and Area settings for an Admin of the Area, or Imports instead of Area settings for anyone else. Share… stays as an action, since sharing is something done often and on the spot; the list of Share Links is in Area settings. The sections Who has access and Share Links leave the bottom of the Area screen. For a Personal Area, Area settings holds Template for new Pages and Imports only. A Guest or a Member who is not Admin of the Area finds Imports in the `…` menu as today, read only, and sees no Area settings. Area icon and colour ([#230](https://github.com/turtle-wiki/turtle/issues/230)) get their place under Name later.

### Old addresses

Every old address keeps working and leads to the new place without a second step:

| Old address | Leads to |
| --- | --- |
| `/settings/connect-ai` | `/settings/you/ai-and-apps` |
| `/settings/connected-apps` | `/settings/you/ai-and-apps`, at Connected apps |
| `/settings/all-connected-apps` | `/settings/workspace/ai-and-apps` |
| `/settings/members` | `/settings/workspace/members` |
| `/settings/groups` | `/settings/workspace/groups` |
| `/settings/agents` | `/settings/workspace/agents` |
| `/settings/pdf-styles` | `/settings/workspace/pdf-styles` |
| `/settings/deleted-areas` | `/settings/workspace/deleted-areas` |

`/settings/connect-ai` matters most: it is the address people have bookmarked and shared to connect an AI client, and the website's screenshots and Turtle's documentation show the Connect AI screen, which both change with #261.

### The command palette

It offers every page of Settings, and Area settings of the Area being looked at, under the names below, as "Settings: Members" and so on, so that they are found by either word. Opening a screen runs no operation, so the term **Command palette** in [GLOSSARY.md](../GLOSSARY.md) changes with #260 to say it lists commands and the settings screens.

### Names

New or changed names, in English and German. Every other name stays as it is. Workspace, Signing in and Share Links keep the names they have today and are listed for their new place.

| English | German | Where |
| --- | --- | --- |
| Settings | Einstellungen | Menu entry, screen heading |
| You | Persönlich | Section of Settings |
| Workspace | Workspace | Section of Settings |
| Language and appearance | Sprache und Darstellung | Page under You |
| Notifications | Benachrichtigungen | Page under You |
| AI and apps | KI und Apps | Page under You and under Workspace |
| Tokens for developers | Tokens für Entwickler | Part of AI and apps under You, was "For developers" |
| Signing in | Anmeldung | Page under Workspace, was a part of Members |
| Share Links | Freigabelinks | Page under Workspace |
| Area settings | Bereichseinstellungen | Menu entry and page of an Area |

Connect AI, Connected apps and All connected apps leave as names of screens; "connect" and "connected" stay in the texts that explain them. **Settings** and **Area settings** go into [GLOSSARY.md](../GLOSSARY.md) with #260 and #262.

## Renames of operations and fields

None are needed. The pages move; the operations behind them stay, and so do every HTTP API and MCP field. A sub-issue that finds it needs one lists it in its pull request for the Release notes, and labels the pull request `needs-decision` if the operation is in a Release ([who decides what](agents/decisions.md)).
