# Settings audit

Where every setting in Turtle lives as of Release 0.8, who changes it, and where it goes in 0.9. This page is the plan for three changes: one Settings screen with sections for You and for the Workspace ([#260](https://github.com/turtle-wiki/turtle/issues/260)), connecting AI as one place that explains itself ([#261](https://github.com/turtle-wiki/turtle/issues/261)) and one place for an Area's settings ([#262](https://github.com/turtle-wiki/turtle/issues/262)). It changes no setting and adds none: the same settings, found where people look for them.

The environment variables are in [Settings](settings.md); this page lists them too, as one of the places a setting lives.

## Who changes settings

- A **Member** changes their own preferences, connected apps and Tokens, and, as Admin of an Area, that Area.
- A **Workspace Admin** is a Member who also manages the Members, the Guests, Groups, Agents, PDF Styles, deleted Areas and the switches for the whole Workspace.
- An **Admin of an Area** changes that Area: its name, who has access, Share Links, its default Template and its imports. Every Member is Admin of their Personal Area.
- A **Guest** changes their own preferences, connected apps and Tokens, and nothing else: a Guest never holds Admin.
- **Whoever runs Turtle** sets the environment variables. They need not have an account.

## Inventory

"How often" is a guess from use: *once* is when Turtle or the person is set up, *now and then* is a few times a year, *often* is weekly or more. "Looked for first" is where someone who has not used Turtle before would look.

### Your own

| Setting | What it changes | Where it lives today | Who | How often | Looked for first |
| --- | --- | --- | --- | --- | --- |
| Profile picture | The picture beside one's name everywhere | Your Profile, `/u/<id>`, reached through **Your Profile** in the account menu | Member, Guest; a Workspace Admin may remove it, there or on Members | Once | Settings, then one's Profile |
| Name, email address, password | Who one is and how one signs in | Not changeable by the person: the name is given when accepting the invitation; the password only changes through a reset link a Workspace Admin creates on Members, or that Turtle mails when asked for on the sign-in screen when it sends mail | — | — | Settings |
| Language | The language of the interface: the browser's, English or German | Account menu, **Language**; command palette, **Change language**. Kept with the account | Member, Guest | Once | Settings, the account menu |
| Appearance | Light, dark or as the system | Account menu, **Appearance**. Kept in this browser only, unlike Language | Anyone signed in | Once per browser | The account menu |
| Mails about Comments | Whether a Mention in a Comment, or a reply in a Thread one wrote in, is mailed | Account menu, **Mails about Comments**, only when Turtle sends mail (`TURTLE_SMTP_URL`) | Member, Guest | Once | Settings, a link in such a mail |
| Connecting an AI client | Not a setting: how to connect Claude or another MCP client, step by step | `/settings/connect-ai`, account menu **Connect AI** | Member, Guest | Once per client | Settings |
| Your connected apps | The apps connected through OAuth and the Tokens made by hand that act as oneself; disconnecting one | `/settings/connected-apps`, account menu **Connected apps** | Member, Guest | Now and then, at once when a laptop is lost | Settings, next to connecting AI |
| Tokens made by hand | A Token for a script or a client without OAuth | **For developers**, at the foot of `/settings/connected-apps` | Member, Guest | Rarely | Settings, next to connecting AI |

### The Workspace

| Setting | What it changes | Where it lives today | Who | How often | Looked for first |
| --- | --- | --- | --- | --- | --- |
| Members and Guests | Inviting a Member, deactivating someone, making a Member Workspace Admin or taking it away, making a Guest a Member, a password reset link, handing over a deactivated Member's Personal Area, removing a picture | `/settings/members`, account menu **Members** | Workspace Admin | Often | Settings › Workspace |
| Email domains that may join | Who becomes a Member on first signing in through the Identity Provider | **Signing in** section of `/settings/members`, only when an Identity Provider is set up | Workspace Admin | Once | Settings › Workspace, under signing in or security |
| Password sign-in for Members | Whether Members may sign in with a password besides the Identity Provider | **Signing in** section of `/settings/members`, only with an Identity Provider | Workspace Admin | Once | As above |
| Tokens need a recent sign-in | After how many days without signing in through the Identity Provider a Member's Tokens stop | **Signing in** section of `/settings/members`, only with an Identity Provider | Workspace Admin | Once | As above, or with connected apps |
| Groups | Creating, renaming and deleting a Group, who is in it, tying it to a group at the Identity Provider | `/settings/groups`, account menu **Groups**; command palette **Create Group** | Workspace Admin | Now and then | Settings › Workspace, next to Members |
| Agents | Creating, renaming and deactivating a standalone Agent, and its Tokens | `/settings/agents`, account menu **Agents** | Workspace Admin | Rarely | Settings › Workspace, near AI |
| All connected apps | Every Member's connected apps and Tokens, to disconnect any | `/settings/all-connected-apps`, account menu **All connected apps** | Workspace Admin | Rarely, at once when someone leaves | Settings › Workspace, near AI |
| Connecting AI on or off | Whether any app may connect, and whether connected apps work; Tokens made by hand keep working | **For Workspace Admins**, at the foot of `/settings/connect-ai`, a screen otherwise about one's own clients | Workspace Admin | Rarely | Settings › Workspace, near AI |
| Share Links on or off | Whether Share Links work anywhere in the Workspace | A button in the **Share Links** section of every Area's screen, shown to a Workspace Admin who is Admin of that Area | Workspace Admin | Rarely | Settings › Workspace, under sharing or security |
| PDF Styles | Creating, changing and deleting a PDF Style, its logo, which one is the default | `/settings/pdf-styles`, account menu **PDF Styles** | Workspace Admin | Now and then | Settings › Workspace |
| Uploaded fonts | Font files every PDF Style can use | A section of `/settings/pdf-styles` | Workspace Admin | Once | With PDF Styles |
| Deleted Areas | Restoring a deleted Area within 30 days | `/settings/deleted-areas`, account menu **Deleted Areas** | Workspace Admin | Rarely | Settings › Workspace, or a Trash |
| Templates for the Workspace | Which Pages every Area offers as a Template | A Page's menu, **Make a Template of the whole Workspace**; there is no list of them | Workspace Admin | Now and then | Settings › Workspace |

### An Area

An Area's screen, `/a/<id>/<name>`, has a `…` menu at its top and, below the tree, sections for its Admins.

| Setting | What it changes | Where it lives today | Who | How often | Looked for first |
| --- | --- | --- | --- | --- | --- |
| Name | The Area's name | `…` › **Rename**; command palette **Rename…** | Admin of the Area; never for a Personal Area | Rarely | Area settings |
| Who has access | Grants to Members, Groups, all Members and Agents; inviting a Guest and withdrawing the invitation | **Who has access** section below the tree, for Admins of an Area that is not a Personal Area. Others see only a sentence naming their own Role | Admin of the Area | Now and then | Area settings, a Share button |
| Share Links | The Share Links made on the Area or inside it: copying, changing, revoking | **Share Links** section below the tree; a new one is made from `…` › **Share…**, a dialog | Admin of the Area; never in a Personal Area or a Demo | Now and then | A Share button, Area settings |
| Template for new Pages | Which Template a new Page in the Area starts from | `…` › **Template for new Pages…**, a dialog | Admin of the Area, Personal Area included | Once | Area settings |
| Imports | What was imported into the Area, and undoing an import | `…` › **Imports**, a dialog | Anyone signed in may look; whoever may change all it created undoes it | Rarely | Area settings, next to importing |
| Deleting the Area | Moves the Area to where a Workspace Admin can restore it | `…` › **Delete Area…** | Admin of the Area; never a Personal Area | Rarely | Area settings, set apart |

The same `…` menu holds actions that are not settings: **Export as PDF**, **Export as Markdown**, **Import Markdown** and **Import from Confluence…**.

A Page or Folder has its own menu with three settings among its actions: **Access…**, which gives it its own Grants or restores Inheritance; **Share…**, a Share Link on it; and, for a Page, making it a Template. They belong to the Page or Folder and stay where they are.

### Whoever runs Turtle

These are environment variables, documented with their defaults in [Settings](settings.md). They are set once, when Turtle is installed, and changed when it moves or gains a feature. Nobody looks for them in the app, but the app says where one decides what someone sees.

| Variable | What it changes | Where it shows in the app |
| --- | --- | --- |
| `TURTLE_DATA` | Where the data lies | Nowhere |
| `TURTLE_HOST`, `TURTLE_PORT` | Where Turtle listens | Nowhere |
| `TURTLE_MAX_ATTACHMENT_MB` | The largest Attachment | Refusing a larger file |
| `TURTLE_MAX_IMPORT_MB` | The largest ZIP to import | Refusing a larger ZIP |
| `TURTLE_PUBLIC_URL` | The address Turtle is reached at | Connect AI says connecting a client needs it |
| `TURTLE_CLIENT_ADDRESS_HEADER` | The client's address behind a proxy | Nowhere |
| `TURTLE_SMTP_URL`, `TURTLE_MAIL_FROM` | Whether and how Turtle sends mail | Members says whether a link was mailed; Mails about Comments shows only with it |
| `TURTLE_DEMO_EMAIL`, `TURTLE_DEMO_PASSWORD`, `TURTLE_DEMO_RESET_HOURS` | Whether this is a Demo | A notice on every screen; no Share Links |
| `TURTLE_PUBLIC` | Whether this is a Public Turtle | A notice on every screen |
| `TURTLE_OIDC_ISSUER`, `TURTLE_OIDC_CLIENT_ID`, `TURTLE_OIDC_CLIENT_SECRET`, `TURTLE_OIDC_NAME`, `TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED`, `TURTLE_OIDC_EXTRA_SCOPES` | The Identity Provider | The sign-in button; the **Signing in** section of Members |
| `TURTLE_OIDC_GROUPS_CLAIM` | Whether a Group can be tied to the Identity Provider | Tying on Groups |
| `TURTLE_LOG_SAVES` | Logging of saves | Nowhere |

## What each role sees

The account menu, from top to bottom:

| Role | Account menu |
| --- | --- |
| Workspace Admin | Your Profile · Members, Groups, All connected apps, Agents, PDF Styles, Deleted Areas · Connect AI, Connected apps · Appearance · Language · Mails about Comments · Sign out · the Release number, when known |
| Member, Admin of an Area | Your Profile · Connect AI, Connected apps · Appearance · Language · Mails about Comments · Sign out · the Release number, when known |
| Guest | As a Member |

Mails about Comments shows only when Turtle sends mail. An Admin of an Area sees the same account menu as any Member; what differs is on the Area's screen.

An Area's `…` menu:

| Role on the Area | `…` menu | Below the tree |
| --- | --- | --- |
| Admin | Export as PDF, Export as Markdown, Import Markdown, Import from Confluence…, Imports, Share…, Template for new Pages… · Rename, Delete Area… | Who has access, Share Links (with the Workspace switch for a Workspace Admin) |
| Admin of a Personal Area | Export as PDF, Export as Markdown, Import Markdown, Import from Confluence…, Imports, Template for new Pages… | Nothing |
| Write, Member or Guest | Export as PDF, Export as Markdown, Import Markdown, Import from Confluence…, Imports | Nothing |
| Read, Member or Guest | Export as PDF, Export as Markdown, Imports | Nothing |
| Reading a Public Turtle without an account | Export as PDF | Nothing |

## What the audit found

1. **The account menu mixes the person's settings with the Workspace's.** A Workspace Admin sees eight screens in a row, six for the Workspace and two for themselves, with nothing between them saying which is which, then Appearance, Language and Mails about Comments as switches in the menu itself.
2. **AI is spread over four screens.** Connect AI explains how to connect a client; Connected apps lists what is connected and holds Tokens made by hand under **For developers**; All connected apps is the same list for everyone; Agents makes accounts of their own for automations. Connect AI also holds the switch that turns connecting AI off for the whole Workspace, on a screen every Member sees. Nothing says how an Agent differs from a connected app.
3. **Two Workspace switches hide where nobody looks for them.** Share Links are turned off for the whole Workspace from the Share Links section of any one Area, and only by a Workspace Admin who is Admin of that Area. Connecting AI is turned off at the foot of Connect AI.
4. **Signing in is a section of Members.** The allowed email domains, password sign-in and how long Tokens last without signing in are settings of their own, about security rather than people, and they show only when an Identity Provider is set up, with no word otherwise on how people sign in.
5. **An Area's settings are in two places.** Who has access and the Share Links are sections below the tree, the rest are dialogs in the `…` menu between exports and imports. A new Share Link is made in a dialog and listed in a section. Nothing shows how an Area is set up.
6. **The command palette opens no settings screen.** It offers Change language, Invite a person and Create Group, and nothing that leads to Members, Connected apps or any other screen. The glossary defines a command as one that runs an operation, so leading to a screen is not one yet.
7. **Appearance is kept in the browser, Language with the account,** side by side in the menu without saying so.
8. **Workspace Templates have no list.** A Workspace Admin makes one from a Page's menu and finds the others only when creating a Page.
9. **A person cannot change their own name or password while signed in.** Their name is set when they join, and a new password comes only from a reset link.

Findings 8 and 9 need something new, so they are not part of 0.9's reorganisation; each is worth an issue of its own.

## How others group their settings

The container this page was written in could not reach the public documentation of these products, so this section is written from general knowledge of them as of 2026 and is worth checking against their documentation.

- **Outline** has one Settings screen with a navigation in groups: **Account** (Profile, Preferences, Notifications, API keys and the applications one has authorised) and **Workspace** (Details, Security, Features, Members, Groups, Templates, Shared links, Import and Export, and the integrations and OAuth applications). A collection's own settings, its name, icon, permissions and sharing, are reached from the collection's menu as **Edit** and **Permissions**.
- **BookStack** separates **My Account** (Profile, Preferences, Notifications, Access & Security with multi-factor authentication and API tokens) from **Settings** for administrators (Customization, Features & Security, Maintenance, Users, Roles, Webhooks, the audit log). A shelf, book or chapter has **Edit** and **Permissions** pages of its own, reached from its actions beside the content.
- **Notion** has one Settings window with **Account** (My account, My settings, My notifications, My connections) above **Workspace** (General, People, Teamspaces, Security, Identity, Connections, Import), the Workspace part only for owners. A teamspace has **Teamspace settings** of its own, with tabs for General, Members and Security, reached from its `…` menu.
- **Confluence** keeps personal settings (profile, editor, email notifications) under the person's avatar, and site-wide administration under a separate **Settings** (global permissions, apps, look and feel, security). Every space has **Space settings** in one place, with tabs for details, permissions, look and feel, and integrations, apart from the space's actions such as export.

All four do the same three things: personal settings apart from the workspace's, in one screen with groups or tabs; workspace settings only for administrators, with security and sign-in as a page of their own; and a space's settings as one page apart from its actions. Each has one place for the person's API tokens and connected applications, and an administrator's page for the integrations of the whole workspace.

## Target structure

### One Settings screen (#260)

The account menu keeps **Your Profile**, a single **Settings** entry, **Appearance** and **Sign out**. Appearance stays there because it is changed by looking, and is also on Preferences. Language and Mails about Comments move to Preferences.

**Settings** opens at `/settings`, a screen with its own navigation in two groups, each page starting with one sentence on what it is for. On a narrow screen the navigation is a list that leads to each page. `/settings` itself shows the first page, Preferences.

| Group | Page | English | German | Address | Holds |
| --- | --- | --- | --- | --- | --- |
| — | the screen | Settings | Einstellungen | `/settings` | |
| You | | You | Für Sie | | Everyone signed in |
| You | Your Profile | Your Profile | Eigenes Profil | `/u/<id>`, unchanged | Picture, name and email as others see them |
| You | Preferences | Preferences | Präferenzen | `/settings/preferences` | Language, Appearance (saying it is kept in this browser), Mails about Comments |
| You | AI and apps | AI and apps | KI und Apps | `/settings/ai` | #261: connecting an AI client, your connected apps, Tokens for developers |
| Workspace | | Workspace | Workspace | | Workspace Admins only |
| Workspace | Members | Members | Mitglieder | `/settings/members` | Members and Guests, inviting |
| Workspace | Signing in | Signing in | Anmeldung | `/settings/sign-in` | Email domains that may join, password sign-in for Members, Tokens need a recent sign-in; without an Identity Provider, one sentence that people sign in with a password and that whoever runs Turtle can set up an Identity Provider |
| Workspace | Groups | Groups | Gruppen | `/settings/groups` | Groups, tying to the Identity Provider |
| Workspace | Share Links | Share Links | Freigabelinks | `/settings/share-links` | The switch for the whole Workspace, moved from the Area screens |
| Workspace | All connected apps | All connected apps | Alle verbundenen Apps | `/settings/all-connected-apps`, unchanged | #261: the switch that turns connecting AI off, then every Member's connected apps and Tokens |
| Workspace | Agents | Agents | Agenten | `/settings/agents`, unchanged | Standalone Agents and their Tokens, with one sentence on how an Agent differs from a connected app |
| Workspace | PDF Styles | PDF Styles | PDF-Stile | `/settings/pdf-styles`, unchanged | PDF Styles and Uploaded fonts |
| Workspace | Deleted Areas | Deleted Areas | Gelöschte Bereiche | `/settings/deleted-areas`, unchanged | Restoring an Area |

"Für Sie" follows the German interface, which addresses people as *Sie*, and the existing heading "Für Workspace-Admins". A Member or Guest sees only the You group; opening a Workspace page without Workspace Admin shows what each screen shows today, that it is only for Workspace Admins.

### Connecting AI as one place (#261)

**AI and apps** (`/settings/ai`) is one page for oneself, in this order:

1. One sentence on what it is for: letting an AI client or another app read and write in Turtle as you, never with more access than you.
2. **Connect an AI client** (*KI-Client verbinden*): today's Connect AI, step by step. When a Workspace Admin turned connecting AI off, this says so instead, as today.
3. **Your connected apps** (*Ihre verbundenen Apps*): today's Connected apps list, with a way to disconnect each, and the notice when they are stopped.
4. **Tokens for developers** (*Tokens für Entwickler*): today's For developers, making a Token by hand.

Under Workspace, **All connected apps** starts with the switch for connecting AI, taken from the foot of Connect AI, then lists every connection. **Agents** stays a page of its own. Each of the three says in one sentence what an Agent is: an account of its own for an automation, not a connection of a person.

### One place for an Area's settings (#262)

**Area settings** (*Bereichseinstellungen*) is a page at `/a/<id>/<name>/settings`, beside the Area's Trash at `/a/<id>/<name>/trash`, for Admins of the Area. Its sections, in order:

| Section | English | German | Today |
| --- | --- | --- | --- |
| Name | Name | Name | `…` › Rename |
| Who has access | Who has access | Wer Zugriff hat | Section below the tree |
| Share Links | Share Links | Freigabelinks | Section below the tree, and making one in `…` › Share… |
| Template for new Pages | Template for new Pages | Vorlage für neue Seiten | `…` › Template for new Pages… |
| Imports | Imports | Importe | `…` › Imports |
| Delete Area, set apart at the end | Delete Area | Bereich löschen | `…` › Delete Area… |

The `…` menu keeps the actions, Export as PDF, Export as Markdown, Import Markdown and Import from Confluence…, and **Share…**, since making a Share Link is something done, not set up. It gains one entry, **Area settings…**, for Admins of the Area, and loses Rename, Template for new Pages, Imports and Delete Area. The sections below the tree move to the settings page, so the Area's screen shows its Pages.

A Personal Area's settings page holds only Template for new Pages and Imports. Who may look at imports but is not Admin of the Area keeps **Imports** in the `…` menu. Someone who is not Admin of the Area keeps the sentence naming their Role, as today. The command palette's **Rename…** for an Area stays.

A Page's or Folder's Access…, Share… and Template stay in its menu.

### Where the old addresses lead

| Address today | Leads to |
| --- | --- |
| `/settings/members` | Settings › Members, the same address |
| `/settings/groups` | Settings › Groups, the same address |
| `/settings/all-connected-apps` | Settings › All connected apps, the same address |
| `/settings/agents` | Settings › Agents, the same address |
| `/settings/pdf-styles` | Settings › PDF Styles, the same address |
| `/settings/deleted-areas` | Settings › Deleted Areas, the same address |
| `/settings/connect-ai` | `/settings/ai` |
| `/settings/connected-apps` | `/settings/ai#connected-apps`; `/settings/connected-apps#for-developers` to `/settings/ai#for-developers` |

An address that moves is replaced in the address bar, so going back does not lead to it again. Mails and Release notes that link the old addresses keep working.

### The command palette

The palette offers every settings page by its new name, in English and German: **Settings**, **Preferences**, **AI and apps**, and, for a Workspace Admin, **Members**, **Signing in**, **Groups**, **Share Links**, **All connected apps**, **Agents**, **PDF Styles** and **Deleted Areas**; for an Admin of the Area being looked at, **Area settings**. Each is named the way the navigation names it, as palette commands are named the way the menus name them. Opening a page runs no operation, so #260 widens the glossary's **Command palette** to commands that lead to a screen.

## Renames of operations and fields

None. The target structure moves screens and changes addresses and texts in the web app; every operation and every API and MCP field keeps its name. Addresses in the web app are not part of the API. If a sub-issue finds that a rename helps after all, it is decided in that pull request, marked `needs-decision` when it touches an operation in a Release.
