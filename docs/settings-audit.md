# Settings audit

Where every setting in Turtle lives today, who changes it, and where it moves in the 0.9 Release, so people find each one where they look for it. Nothing is added and nothing is removed: the same settings, in fewer and clearer places. This page is the plan for the issues that carry it out:

- [#260](https://github.com/turtle-wiki/turtle/issues/260): one Settings screen with sections for You and for the Workspace
- [#261](https://github.com/turtle-wiki/turtle/issues/261): connecting AI as one place that explains itself
- [#262](https://github.com/turtle-wiki/turtle/issues/262): one place for an Area's settings

It describes the web app as of Release 0.7. The settings of whoever runs Turtle, the environment variables, are in [Settings](settings.md) and stay there.

## Who sees what today

The account menu, at the foot of the sidebar, is the way to every settings screen. From top to bottom it holds:

| Item | English | German | Shown to |
| --- | --- | --- | --- |
| Own Profile | Your Profile | Eigenes Profil | Members and Guests |
| Screen | Members | Mitglieder | Workspace Admins |
| Screen | Groups | Gruppen | Workspace Admins |
| Screen | All connected apps | Alle verbundenen Apps | Workspace Admins |
| Screen | Agents | Agenten | Workspace Admins |
| Screen | PDF Styles | PDF-Stile | Workspace Admins |
| Screen | Deleted Areas | Gelöschte Bereiche | Workspace Admins |
| Screen | Connect AI | KI verbinden | Members and Guests |
| Screen | Connected apps | Verbundene Apps | Members and Guests |
| Choice | Appearance: As the system, Light, Dark | Darstellung | Members and Guests |
| Choice | Language: Same as browser, English, Deutsch | Sprache | Members and Guests |
| Switch | Mails about Comments | E-Mails zu Kommentaren | Members and Guests, when Turtle sends mail |
| Action | Sign out | Abmelden | Members and Guests |

So the four people the audit looks at see this:

- **A Member** sees their Profile, Connect AI, Connected apps, Appearance, Language and, when Turtle sends mail, Mails about Comments. Areas they are Admin of have the settings in the next list; their Personal Area has only a Template for new Pages.
- **A Workspace Admin** sees what a Member sees, and six more screens above it with nothing to set them apart: Members, Groups, All connected apps, Agents, PDF Styles, Deleted Areas. Two Workspace switches are not on any of them: Share Links on or off is at the foot of every Area screen they are Admin of, and connecting AI on or off is at the foot of Connect AI, a screen everyone has.
- **An Admin of an Area** sets it up from the `…` menu on the Area screen, which holds, in this order: Export as PDF, Export as Markdown, Import Markdown, Import from Confluence…, Imports, Share…, Template for new Pages…, then Rename and Delete Area…. Five of these are settings, four are actions. Below the Area's Pages and Folders the Area screen shows **Who has access** (the Grants) and **Share Links**, so the Area's set-up is split between a menu and the foot of a page of content.
- **A Guest** sees what a Member sees, without a Personal Area. They are never Admin of anything, so they change nothing but their own settings.
- **Someone reading a Public Turtle without an account** has no account menu; they choose the language on the sign-in screen, and the appearance follows their system.

## Inventory

Every setting, one row each. *Who* is who may change it; *How often* is a rough guess from how Turtle is used: **once** when Turtle or an Area is set up, **sometimes** a few times a year, **often** every week or more. *Looks first* is where someone who has never seen Turtle would look for it.

### Your own

| Setting | What it changes | Where it lives today | Who | How often | Looks first |
| --- | --- | --- | --- | --- | --- |
| Profile picture | The picture others see beside your name; your initials without one | Your Profile (`/u/<id>/<name>`): Choose picture, Replace picture, Remove picture (`set_profile_picture`, `remove_profile_picture`) | the person | once | Settings, under You |
| Name and email address | What others see | Shown on your Profile; no operation changes them after the account exists | nobody | — | Settings, under You |
| Password | How you sign in | Only through a reset link: Forgot password on the sign-in screen when Turtle sends mail, else a link a Workspace Admin makes on Members | the person, with a link | sometimes | Settings, under You |
| Language | The language of the web app in every browser you sign in with | Account menu, Language; command palette, Change language (`set_language`). Signed out: the sign-in screen, kept in that browser | the person | once | Settings, under You |
| Appearance | As the system, Light or Dark | Account menu, Appearance; kept in this browser only, not with the account. Signed out, it follows the system | the person | once | Settings, under You |
| Mails about Comments | Whether Turtle mails you when a Comment mentions you or someone replies in a Thread you wrote in | Account menu, a switch shown only when Turtle sends mail (`set_comment_mails`) | the person | once | Settings, under You |
| Connected apps | The AI clients and other apps you allowed through OAuth, each with its Token; Disconnect revokes it | Connected apps (`/settings/connected-apps`) (`list_tokens`, `revoke_token`) | the person | sometimes | Settings, under You, with connecting AI |
| Tokens made by hand | A Token for a script or a client without OAuth, shown once | Connected apps, For developers (`create_token`) | the person | sometimes | Settings, under You, with connecting AI |
| How to connect an AI client | Not a setting: steps for Claude, Claude Code and other MCP clients, with Turtle's MCP address | Connect AI (`/settings/connect-ai`) (`describe_connecting`) | — | once | Settings, under You, with connected apps |
| Allowing an app | Not a setting: the answer to an app asking to connect | The Allow screen an app sends you to (`/authorize`) | the person | sometimes | where the app sends you, unchanged |

### The Workspace

| Setting | What it changes | Where it lives today | Who | How often | Looks first |
| --- | --- | --- | --- | --- | --- |
| Inviting a Member | A link to join, mailed or to pass on, working once for seven days | Members (`/settings/members`), Invite a person; command palette, Invite a person (`invite_member`) | Workspace Admin | often | Settings, Workspace, Members |
| Workspace Admin | Whether a Member manages the others | Members, Make Workspace Admin / Remove Workspace Admin (`set_workspace_admin`) | Workspace Admin | sometimes | Members |
| Guest to Member | Makes a Guest a Member, never back | Members, Make Member (`make_member`) | Workspace Admin | sometimes | Members |
| Deactivating a Member | Signs them out at once, for good | Members, Deactivate (`deactivate_member`) | Workspace Admin | sometimes | Members |
| Password reset link | A link to pass on to someone who forgot their password | Members, Password reset link (`create_password_reset`) | Workspace Admin | sometimes | Members |
| Someone's picture | Removes another person's picture | Members, Remove picture; their Profile (`remove_profile_picture`) | Workspace Admin | rarely | Members |
| Handing over a Personal Area | Moves a deactivated Member's Personal Area into a Folder in another Area | Members, Hand over Personal Area… (`hand_over_personal_area`) | Workspace Admin | rarely | Members |
| Email domains that may join | People from these domains become Members the first time they sign in through the Identity Provider | Members, a **Signing in** section shown only with an Identity Provider (`set_allowed_email_domains`) | Workspace Admin | once | Settings, Workspace, Signing in |
| Password sign-in for Members | Off: Members sign in only through the Identity Provider; Guests keep passwords | Members, Signing in (`set_member_password_sign_in`) | Workspace Admin | once | Signing in |
| Tokens need a recent sign-in | After how many days without a sign-in through the Identity Provider a Member's connected apps and Tokens stop | Members, Signing in (`set_tokens_need_sign_in`) | Workspace Admin | once | Signing in |
| Groups | Creating, renaming, deleting a Group and who is in it | Groups (`/settings/groups`); command palette, Create Group (`create_group`, `rename_group`, `delete_group`, `add_group_member`, `remove_group_member`) | Workspace Admin | sometimes | Settings, Workspace, Groups |
| Tying a Group | Who is in a Group comes from a group at the Identity Provider | Groups, Tie to / Untie, only with the groups claim set (`tie_group`) | Workspace Admin | once | Groups |
| Standalone Agents | Creating, renaming and deactivating one, and its Tokens | Agents (`/settings/agents`) (`create_agent`, `rename_agent`, `deactivate_agent`, `create_token`, `revoke_token`) | Workspace Admin | sometimes | Settings, Workspace, Agents; today often mistaken for connecting AI |
| Connecting AI on or off | Off: no app can connect and connected apps stop; Tokens made by hand keep working | The foot of Connect AI, under For Workspace Admins (`set_connecting_ai`) | Workspace Admin | rarely | Settings, Workspace, with every connected app |
| Every Member's connected apps | Sees and disconnects any Member's connected apps and Tokens | All connected apps (`/settings/all-connected-apps`) (`list_members_tokens`, `revoke_token`) | Workspace Admin | sometimes | Settings, Workspace, with the switch above |
| Share Links on or off | Off: no Share Link of any Area works and none can be made; they are kept | The **Share Links** section at the foot of each Area screen the Workspace Admin is Admin of: Turn off Share Links for the Workspace (`set_share_links`) | Workspace Admin | rarely | Settings, Workspace; nobody looks for a Workspace switch inside one Area |
| PDF Styles | Creating, editing, deleting a PDF Style, its logo, and which one is the default | PDF Styles (`/settings/pdf-styles`) (`create_pdf_style`, `update_pdf_style`, `set_pdf_style_logo`, `remove_pdf_style_logo`, `set_default_pdf_style`, `delete_pdf_style`) | Workspace Admin | sometimes | Settings, Workspace, PDF Styles |
| Uploaded fonts | Fonts every PDF Style can use | PDF Styles, Fonts (`upload_font`, `delete_font`) | Workspace Admin | once | PDF Styles |
| Deleted Areas | Restoring an Area within 30 days | Deleted Areas (`/settings/deleted-areas`) (`restore_area`) | Workspace Admin | rarely | Settings, Workspace, Deleted Areas |
| Templates for the whole Workspace | Not a setting of its own: a Page is made one from its menu | The Entry menu of a Page, Make a Template for the Workspace (`set_template`) | Workspace Admin | sometimes | the Page, unchanged |

### An Area

| Setting | What it changes | Where it lives today | Who | How often | Looks first |
| --- | --- | --- | --- | --- | --- |
| Name | The Area's name | `…` menu, Rename; command palette, Rename (`rename_area`) | Admin of the Area | rarely | Area settings |
| Who has access | Grants to Members, Groups, Agents and all Members; Guests invited | The foot of the Area screen, Who has access (`set_grant`, `remove_grant`, `invite_guest`, `withdraw_guest_invitation`) | Admin of the Area, not in a Personal Area | sometimes | Area settings |
| Share Links | Making, changing and revoking the Area's Share Links | `…` menu, Share…; the foot of the Area screen, Share Links (`create_share_link`, `change_share_link`, `revoke_share_link`) | Admin of the whole Area, not in a Personal Area or a Demo | sometimes | Area settings |
| Template for new Pages | Which Template new Pages there start from | `…` menu, Template for new Pages… (`set_default_template`) | Admin of the Area, the Personal Area's Member included | once | Area settings |
| Imports | Every import into the Area, with its report and Undo | `…` menu, Imports (`list_imports`, `undo_import`) | listed for whoever reads the Area; undone by someone with Write on all it created | rarely | Area settings |
| Deleting the Area | Moves it to Deleted Areas for 30 days | `…` menu, Delete Area… (`delete_area`) | Admin of the Area, not in a Personal Area | rarely | the end of Area settings |

Not settings, and they stay actions in the `…` menu: New Page, Export as PDF, Export as Markdown, Import Markdown, Import from Confluence….

### A Page or Folder

Who has access… (its own Grants, breaking and restoring Inheritance), Share…, and making it a Template stay in the Entry menu of that Page or Folder. They belong to one Entry, and people look for them there.

### Whoever runs Turtle

Every environment variable in [Settings](settings.md): `TURTLE_DATA`, `TURTLE_HOST`, `TURTLE_PORT`, `TURTLE_MAX_ATTACHMENT_MB`, `TURTLE_MAX_IMPORT_MB`, `TURTLE_PUBLIC_URL`, `TURTLE_CLIENT_ADDRESS_HEADER`, `TURTLE_SMTP_URL`, `TURTLE_MAIL_FROM`, `TURTLE_DEMO_EMAIL`, `TURTLE_DEMO_PASSWORD`, `TURTLE_DEMO_RESET_HOURS`, `TURTLE_PUBLIC`, the `TURTLE_OIDC_*` variables and `TURTLE_LOG_SAVES`. They are set once when Turtle is installed and changed with a restart. They stay environment variables: whoever runs Turtle looks for them in `compose.yml` and in the documentation, not in the web app.

The web app only shows their effect, scattered: Connect AI says when `TURTLE_PUBLIC_URL` is missing, Members says whether invitations are mailed, Signing in appears only with an Identity Provider, a banner says when the Turtle is public or a Demo. The target structure keeps each of these where it is and adds one sentence where a Workspace Admin will look for the missing piece: Signing in, without an Identity Provider, says that whoever runs Turtle can set one up and links to [Signing in through an Identity Provider](oidc.md).

## What the audit found

1. **Nothing separates your settings from the Workspace's.** In the account menu, six Workspace screens come before two personal ones, with no heading. A Workspace Admin cannot tell which of their changes reach everyone.
2. **Three screens for one thing.** Connect AI, Connected apps and All connected apps are the same connections seen three ways: how to make one, yours, and everyone's. They point to each other only in passing, in a sentence or a link. Agents sits among them and is something else, an account of its own for an automation.
3. **Two Workspace switches hide where nobody looks.** Connecting AI on or off is at the foot of Connect AI, a screen for everyone. Share Links on or off is at the foot of every single Area screen.
4. **Signing in is inside Members.** The Identity Provider options are a section at the foot of Members, shown only when there is a provider.
5. **An Area's set-up is in two places.** Five settings are dialogs in the `…` menu among four actions, and Who has access and Share Links are below the list of Pages. Nothing shows how an Area is set up at a glance.
6. **Personal preferences are menu items.** Appearance, Language and Mails about Comments are choices inside the account menu, so the menu grows with each preference and nothing explains them.
7. **The command palette opens no settings screen.** Each of its commands runs one operation; only Create Group leads to a settings screen, Groups, after creating one.

## How others group their settings

Taken from general knowledge of these products, not from their documentation: the container this page was written in could not reach their sites. Their menus change between versions, so take the details as an outline.

- **Outline** has one Settings screen with its own sidebar in two groups: *Account* (profile, preferences, notifications, API keys and connected apps) and *Workspace* (details, members, groups, security, sharing, templates, integrations, import and export), the second only for admins. A collection's name, access and sharing are edited from that collection.
- **BookStack** separates *My Account* (profile, preferences, notifications, access and security, API tokens) from the admin's *Settings* (features and security, customisation, registration), *Users*, *Roles* and *Maintenance*. Each shelf, book and page has its own *Edit* and *Permissions* views.
- **Notion** opens one Settings window whose sidebar starts with *Account* (my account, my settings, my notifications, my connections) and continues with *Workspace* (general, people, teamspaces, security, identity and provisioning, connections, import, billing). A teamspace has its own settings with members, permissions and security.
- **Confluence** keeps three levels apart: *Personal settings* (profile, email notifications, editor and language), *Space settings* for each space (details, permissions, look and feel, integrations), and site *Administration* (users and groups, security, general configuration).

All four put personal settings and organisation settings on separate, labelled parts of one place, and give a space or collection a settings view of its own, apart from its content. None puts a switch for the whole organisation inside one space. Turtle's target follows that common shape.

## Target structure

### Settings ([#260](https://github.com/turtle-wiki/turtle/issues/260))

One Settings screen at `/settings`, with navigation down its side and, on a narrow screen, a list that leads to each page. Each page starts with one sentence on what it is for. The **Workspace** section is shown to Workspace Admins only.

| Section | Page | Address | Holds |
| --- | --- | --- | --- |
| You | Profile | `/settings/profile` | Your picture, name and email address, and a link to your Profile as others see it |
| You | Preferences | `/settings/preferences` | Language, Appearance (with "kept in this browser"), Mails about Comments when Turtle sends mail |
| You | AI and apps | `/settings/ai` | See #261 |
| Workspace | Members | `/settings/members` | Invite a person, the list with Workspace Admin, Make Member, Deactivate, Password reset link, Remove picture, Hand over Personal Area |
| Workspace | Signing in | `/settings/signing-in` | Email domains that may join, Password sign-in for Members, Tokens need a recent sign-in; without an Identity Provider, one sentence on setting one up |
| Workspace | Groups | `/settings/groups` | Unchanged |
| Workspace | Agents | `/settings/agents` | Unchanged, with one sentence on how an Agent differs from a connected app |
| Workspace | AI and apps | `/settings/workspace-ai` | See #261 |
| Workspace | Share Links | `/settings/share-links` | Share Links on or off for the Workspace, moved from the Area screens |
| Workspace | PDF Styles | `/settings/pdf-styles` | PDF Styles and Fonts, unchanged |
| Workspace | Deleted Areas | `/settings/deleted-areas` | Unchanged |

`/settings` itself opens Profile. The account menu keeps Your Profile, gets one **Settings** entry in place of the eight screens and the three choices, and keeps Appearance, since it is changed in a hurry when a screen is too bright, and Sign out. Language and Mails about Comments leave the menu for Preferences.

### AI and apps ([#261](https://github.com/turtle-wiki/turtle/issues/261))

**You → AI and apps** (`/settings/ai`) joins Connect AI and Connected apps, in this order:

1. One sentence: an AI client such as Claude reads and writes in Turtle as you, never with more access than you.
2. **Connect an AI client**: Turtle's MCP address and the steps for Claude, Claude Code and other clients, as on Connect AI today, with its notices when connecting AI is off, when there is no public address and when claude.ai probably cannot reach Turtle.
3. **Your connected apps**: what you connected, each with Disconnect, and the notice when they are stopped until you sign in through the Identity Provider.
4. **Tokens for developers** (`#for-developers`, as today): making a Token by hand.

**Workspace → AI and apps** (`/settings/workspace-ai`) joins the switch and the overview:

1. **Connecting AI**: the switch, moved from the foot of Connect AI, with what turning it off does.
2. **Every connected app**: All connected apps as today.
3. One sentence leading to Agents: an Agent is an account of its own for an automation, not a connection of a person.

### Area settings ([#262](https://github.com/turtle-wiki/turtle/issues/262))

One **Area settings** page per Area at `/a/<id>/<name>/settings`, beside the Trash's `/a/<id>/<name>/trash`. The `…` menu gets one entry, Area settings, in place of Share…, Template for new Pages…, Imports, Rename and Delete Area…, and keeps the actions: Export as PDF, Export as Markdown, Import Markdown, Import from Confluence…. Who has access and Share Links leave the foot of the Area screen, which then shows only the Area's Pages and Folders.

| Section | Holds | Shown to |
| --- | --- | --- |
| Name | Rename | Admins of the Area, not in a Personal Area |
| Who has access | Grants and Guests, as on the Area screen today | Admins of the Area, not in a Personal Area |
| Share Links | Share…, the list of the Area's Share Links, and the notice when a Workspace Admin turned them off | Admins of the whole Area, not in a Personal Area or a Demo |
| Template for new Pages | The default Template | Admins of the Area, the Personal Area's Member included |
| Imports | Every import, its report and Undo | whoever reads the Area and is signed in, as today |
| Delete Area | Set apart at the end | Admins of the Area, not in a Personal Area |

The page is open to everyone signed in who can read the Area and shows only the sections they may see, so a Personal Area shows Template for new Pages and Imports, and someone who only reads an Area shows Imports alone. Who has access stays for Admins: `list_grants` needs the Admin Role, so showing it to readers would be a new feature and a change to an operation, which this audit leaves out. A Page or Folder keeps Who has access… and Share… in its Entry menu.

### Old addresses

| Today | Leads to |
| --- | --- |
| `/settings/members` | `/settings/members`, the same page inside Settings |
| `/settings/groups` | `/settings/groups`, the same |
| `/settings/agents` | `/settings/agents`, the same |
| `/settings/pdf-styles` | `/settings/pdf-styles`, the same |
| `/settings/deleted-areas` | `/settings/deleted-areas`, the same |
| `/settings/connect-ai` | `/settings/ai` |
| `/settings/connected-apps` | `/settings/ai`, at Your connected apps |
| `/settings/connected-apps#for-developers` | `/settings/ai#for-developers` |
| `/settings/all-connected-apps` | `/settings/workspace-ai` |
| Signing in, at the foot of `/settings/members` | `/settings/signing-in` |
| Share Links on or off, at the foot of `/a/<id>/<name>` | `/settings/share-links` |
| The `…` menu dialogs of `/a/<id>/<name>` | `/a/<id>/<name>/settings` |

A redirect replaces the old address in the browser's history, so Back does not return to it. Someone without the Workspace Admin role who opens a Workspace page gets the message the screen gives today, "Only a Workspace Admin can …".

### Names in English and German

Following `GLOSSARY.md`. Settings, Preferences and the section names are ordinary words, not domain terms, so they get no entry there.

| English | German | Where |
| --- | --- | --- |
| Settings | Einstellungen | account menu entry, screen title |
| You | Eigene Einstellungen | section of Settings; not Persönlich, which the sidebar already uses for the Personal Area |
| Workspace | Workspace | section of Settings |
| Profile | Profil | You |
| Preferences | Präferenzen | You |
| AI and apps | KI und Apps | You, and Workspace |
| Connect an AI client | KI-Client verbinden | part of You → AI and apps |
| Your connected apps | Ihre verbundenen Apps | part of You → AI and apps |
| Tokens for developers | Tokens für Entwickler | part of You → AI and apps, in place of For developers / Für Entwickler |
| Connecting AI | Verbinden von KI | part of Workspace → AI and apps |
| Every connected app | Alle verbundenen Apps | part of Workspace → AI and apps |
| Members | Mitglieder | Workspace, unchanged |
| Signing in | Anmeldung | Workspace, the heading it has today |
| Groups | Gruppen | Workspace, unchanged |
| Agents | Agenten | Workspace, unchanged |
| Share Links | Freigabelinks | Workspace |
| PDF Styles | PDF-Stile | Workspace, unchanged |
| Deleted Areas | Gelöschte Bereiche | Workspace, unchanged |
| Area settings | Bereichseinstellungen | `…` menu entry, page title |
| Name | Name | Area settings |
| Who has access | Wer Zugriff hat | Area settings, unchanged |
| Template for new Pages | Vorlage für neue Seiten | Area settings, unchanged |
| Imports | Importe | Area settings, unchanged |
| Delete Area | Bereich löschen | Area settings, unchanged |

Connect AI / KI verbinden, Connected apps / Verbundene Apps and All connected apps / Alle verbundenen Apps go as screen names. The glossary's **Token** entry names the "Connected apps" page; #261 changes that sentence to "AI and apps".

### The command palette

The palette lists commands that each run one operation, and opening a screen runs none. #260 adds a second kind of item, **Go to**, that only opens a page: one for each Settings page under its name above, offered to those who may open it, in English and German, and Area settings for the Area being looked at. Each matches its name and the word for settings in the language shown ("Settings", "Einstellungen"), so typing either lists them all.

## Renames

None. The target structure moves screens and texts, and every operation and API or MCP field keeps its name: `set_connecting_ai` still turns connecting AI on or off and `set_share_links` Share Links, and nothing reads the screens' addresses but the web app, whose old addresses redirect. Should one of the sub-issues find it needs a rename after all, its pull request lists it for the Release notes and, if the operation is in a Release, asks the maintainer as `needs-decision` ([Who decides what](agents/decisions.md)).
