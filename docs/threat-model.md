# Threat model

Who may try to get into a Turtle, what they are after, and what keeps each of them out. It was written for the security review of #258 against [OWASP ASVS 4.0.3](https://github.com/OWASP/ASVS/tree/v4.0.3/4.0) level 1, at commit `14f2a7d` on `main`, which differs from Release 0.6.0 only in the search syntax, find and replace and the PDF Export of a single Page. `SECURITY.md` says when this review was done.

Line numbers point at that commit; follow the function names when the lines have moved.

## What is worth protecting

- **Pages and their Attachments, Comments and Versions**: an Area's content is for those with a Role on it, a Subtree with its own Grants for those it names, and a Personal Area for its Member alone ([ADR-0008](adr/0008-personal-areas-are-private-to-their-member.md)).
- **Who people are**: a Profile, a name or a picture reaches only those who may see it (`CODING_STANDARDS.md`, "Hidden is not found").
- **Credentials**: passwords, sessions, Tokens, OAuth access and refresh tokens, Share Link secrets, invitation and reset links.
- **The server itself**: its data directory, its memory and processor time, and the mail it sends.

## Where checks are made

One operation layer is the only place that decides who may do what ([ADR-0005](adr/0005-one-operation-layer-behind-ui-api-and-mcp.md)). The web app, the HTTP API, MCP and the editing WebSocket find the caller and call into it:

- `Catalogue::call_from` (`server/src/ops/mod.rs:640-659`) refuses browser-only operations to any Token and changing operations to a read-only Token. An operation counts as changing unless it says otherwise (`ops/mod.rs:693`).
- `permissions::role_on` (`server/src/ops/permissions.rs:120-206`) gives the caller's Role on a node. A node that is missing, in the Trash, or not granted gives no Role, and the caller is told it is not found.
- A route that is not an operation, such as `GET /api/attachments/{id}`, `POST /api/uploads` and `/ws/{page}`, calls the same functions in `ops` (`server/src/main.rs:369-458`, `ops/import/uploads.rs:67-69`).

## Attackers and what keeps them out

### An anonymous visitor to a Turtle that is not public

- Without a session they are `Principal::Anonymous` (`http_api.rs:322-333`). `areas::signed_in` and `areas::reading` refuse them (`ops/areas.rs:302-318`), and the routes for Attachments, Markdown and the WebSocket answer 401 (`main.rs:369-419`).
- `/p/…` and `/a/…` give the bare web app, `sitemap.xml` and `llms.txt` are not found, and `robots.txt` refuses every crawler (`public_turtle.rs:59-74`, `ops/public.rs:340-351`).
- **Guessing a password.** Five failures per email address and twenty per client (an IPv6 /64 counts as one) in 15 minutes, counted before the password is hashed and whether or not an account has the address (`ops/attempts.rs:16-42`, `ops/accounts.rs:338-342`). The answer is the same for a wrong password, an unknown address and an account that cannot sign in with a password, and a dummy hash keeps the time the same (`accounts.rs:335-367, 513-519`). Passwords are hashed with Argon2id (`accounts.rs:491-511`).
- **Guessing a link.** Sessions, invitation and reset links are 256-bit random secrets kept only as SHA-256 digests (`accounts.rs:470-489, 521-525`; `ops/members.rs:603-623`). Invitation links last 7 days and reset links 24 hours, and using one deletes all of the Member's reset links (`members.rs:74-77, 507-522`). Their attempts are counted like sign-ins (`members.rs:627-647`). A mailed link is built from `TURTLE_PUBLIC_URL`, never from the request's Host (`members.rs:557-563`).
- **Making a signed-in Member act for them (CSRF).** The session cookie is `HttpOnly; SameSite=Strict` (`http_api.rs:376-381`). Operations take only `application/json` (`http_api.rs:205-215`), so a form on another site cannot send one. Uploads take only a ZIP or `application/octet-stream` (`http_api.rs:124-130`). Turtle sends CORS headers only on the OAuth endpoints, which do not read the cookie (`oauth.rs:86-104`).
- **Learning about Turtle from errors.** An internal failure is logged on the server and answered with "Something went wrong inside Turtle." (`ops/mod.rs:528-535`, `http_api.rs:393-402`).

### An anonymous visitor to a Public Turtle

A Public Turtle is public as a whole ([ADR-0015](adr/0015-a-public-turtle-is-public-as-a-whole.md)). That includes a Subtree with its own Grants, unlike a Share Link.

- They are `PublicReader` (`http_api.rs:331`), with Read on every node outside a Personal Area (`permissions.rs:166-175`), and Personal Areas are left out of what they can list (`permissions.rs:379-388`).
- They never get more than Read: every change needs signing in or the Write Role, and the matrix in `ops/every_operation.rs` checks the anonymous public caller on every operation.
- They never see who wrote a Page (`ops/tree.rs:382-386`), a Profile (`ops/profiles.rs:181-194`), a Version, a Comment or the Trash. On the editing WebSocket their frames are dropped and they are sent no presence and no Comments (`main.rs:697, 733`; `live.rs:727-738`).
- Page content written into the HTML for search engines is Markdown made into HTML with HTML in the Markdown kept as text (`public_turtle.rs:310, 364-377`).

### A Share Link holder

A Share Link leaves out Subtrees with their own Grants ([ADR-0016](adr/0016-a-share-link-leaves-out-subtrees-with-their-own-grants.md)).

- The secret is 256 bits (`ops/share_links.rs:219`). An unknown, revoked, expired or turned-off link and one in the Trash all answer the same 404, checked on every request (`share_links.rs:191, 506-527`; `share_reader.rs:78-104`).
- `ShareReader` is made only by `share_links::open` (`share_links.rs:458-467`). What it reads is decided by `permissions::shares` (`permissions.rs:211-227`): the root and what the same node governs, never a Personal Area. Moving the root to another Area revokes the link (`ops/moves.rs:125`).
- The share reader has routes for Pages, their Attachments, search within the link and the PDF Export (`share_reader.rs:43-53`), and none for Comments, Versions, Profiles, Backlinks or Tags, which the operations refuse too (`ops/tags.rs:59-61`, `ops/links.rs:99-101`).
- A link's password is hashed with Argon2id, its attempts are counted (`share_links.rs:485`, `attempts.rs:128-131`), and the proof of unlocking is tied to the password, so a new password locks out those who knew the old one (`share_links.rs:495-497`).
- Its pages carry a strict Content Security Policy, `Referrer-Policy: no-referrer`, `no-store`, `noindex` and `nosniff` (`share_reader.rs:521-530`).
- Only an Admin of the whole Area makes or changes links, never in a Personal Area or a demo (`share_links.rs:295-327`).

### A Guest

- Holds only the Grants made to them by name, never through All Members or a Group (`permissions.rs:446-459`), and never Admin (`ops/guests.rs:192-197`, `ops/grants.rs:192-196`).
- Cannot make an Area (`areas.rs:89-94`) or a Quick Note (`ops/quick_notes.rs:71-73`), and sees only the Profiles of people they share an Area or Page with (`profiles.rs:182-232`).

### A Member, by Role

- **Read**: every change needs Write (`tree.rs:435-444`, `moves.rs:70`, `trash.rs:165`, `tags.rs:123`). A Reader may comment by design; only a Comment's author edits it and only its author or an Admin deletes it (`ops/comments.rs:412, 466`).
- **Write**: setting and removing Grants needs Admin (`grants.rs:351-355`, `areas.rs:178-180`), breaking and restoring Inheritance needs Area Admin (`grants.rs:284-295`), and making a Workspace Template needs Workspace Admin (`ops/templates.rs:161-165`).
- **Admin of a Subtree**: manages Grants only on the Subtrees with their own Grants they are Admin of, and cannot remove an Area Admin (`grants.rs:299-306, 347-363`).
- **Area Admin**: bounded by the Area; an Area keeps at least one person as Admin (`grants.rs:314-331`).
- **Workspace Admin**: Admin of every node outside the Personal Areas, which are checked first (`permissions.rs:184-194`). Only a Workspace Admin manages Members, Groups, sign-in settings, fonts and logos (`members.rs:661-664`, `groups.rs:206-243`, `fonts.rs:113`, `pdf_styles.rs:259`).
- **Everyone else's Personal Area** is closed to them in search, Backlinks, Tags, Recent, Templates, Quick Notes and Comment mails (`ops/search.rs:158`, `links.rs:104-158`, `tags.rs:65-77`, `recent.rs:71`, `templates.rs:139, 242`, `quick_notes.rs:137`, `comments.rs:575, 1104`).
- **Hidden is not found**: search, Backlinks and Tags ask `role_on` Page by Page before answering (`ops/search.rs:95-99, 154-160`).
- **After losing access** an open editor is checked again on every change of Grants, Groups, Trash, moves, Members and Tokens, and every 15 seconds besides, and is closed (`main.rs:54, 542-543, 625-688`). Every update it sends is checked for Write (`main.rs:702-705`).
- **A deactivated Member** loses every session (`members.rs:183`), and their sessions and Tokens count as nobody (`accounts.rs:396-397`, `ops/tokens.rs:438-439`).

### An Agent and its Token

- A Token is a 256-bit secret kept only as a SHA-256 digest and looked up by it, so its value is never compared in the clear (`tokens.rs:192-214, 427-460`). It travels only in the `Authorization` header, and a wrong one is refused rather than falling back to the cookie (`http_api.rs:322-351`).
- A Token can only take away: an Area limit and read-only both lower the owner's Role (`permissions.rs:131-143`), and an Area limit can name only Areas its maker can read (`tokens.rs:247-256`) and takes away Workspace Admin standing (`ops/mod.rs:480-487`).
- A Token cannot sign in, make Tokens or manage them (`ops/mod.rs:648-654`).
- Revoking a Token takes effect on the next request, and open editors are closed (`tokens.rs:365-373`). A Token that stops for want of a recent sign-in is refused (`tokens.rs:467-471`).
- A standalone Agent holds only the Grants made to it by name and is managed only by a Workspace Admin (`ops/agents.rs:126-128`, `permissions.rs:53-62`).
- MCP offers the operations through `Catalogue::call` and nothing beside them, hides browser-only ones, and refuses requests from a foreign `Origin` (`mcp.rs:55-60, 121-128, 177-217`).

### An OAuth client

Turtle is its own OAuth authorization server ([ADR-0010](adr/0010-turtle-is-its-own-oauth-authorization-server.md)).

- Redirect addresses must be `https`, or `http` to the loopback address, and a request must name one of its client's exactly (`ops/connections.rs:135-177`).
- PKCE with S256 is required (`connections.rs:413-430, 719-724`).
- A code lasts 5 minutes and works once; using it again revokes the connection (`connections.rs:71, 550-610`).
- An access token lasts an hour; a refresh token is replaced on every use, using an old one ends the connection, and a connection unused for 90 days ends (`connections.rs:626-694`).
- A connection is a Token of the Member who allowed it, limited by what they chose on the consent screen (`connections.rs:359-385`), and consent comes only from a browser session (`connections.rs:201-209`).
- A Workspace Admin can turn connecting AI off (`tokens.rs:464-466`).

### An Identity Provider that lies

An Identity Provider only says who someone is ([ADR-0017](adr/0017-an-identity-provider-only-says-who-someone-is.md)); it is trusted for that and nothing more.

- The ID token must be signed with an asymmetric algorithm the provider announces, by a key from its JWKS; `none` and HMAC are refused. Its issuer, audience, `exp`, `nbf`, nonce and `azp` are checked (`oidc.rs:74-84, 561-596`), with tests for each (`oidc/tests.rs:107-123`). The discovery document must name the configured issuer, and its endpoints must be `https` (`oidc.rs:257-268, 467`).
- The sign-in in progress is tied to the browser by a cookie and its state works once (`oidc.rs:407-444`).
- Accounts are linked by issuer and subject. An email address is trusted only when the provider says it is verified, or when it says nothing and the operator chose to trust that (`ops/identity_provider.rs:407-416, 472-481`). An address already linked to another subject is refused (`identity_provider.rs:484-499`).
- Nobody new gets in without an invitation or an allowed email domain (`identity_provider.rs:504-546`), and Turtle keeps none of the provider's tokens.
- **What stays:** by design, a provider can sign in as anyone it has linked, and as anyone not yet linked whose address it calls verified, Workspace Admins included. Only an operator who trusts the provider sets `TURTLE_OIDC_ISSUER`.

### An uploaded file or an import archive

Attachments live beside the database ([ADR-0009](adr/0009-attachment-files-live-beside-the-database.md)), and a ZIP to import is uploaded ahead of the operation ([ADR-0014](adr/0014-a-zip-to-import-is-uploaded-ahead-of-the-operation.md)).

- **Who.** The caller is identified before an upload's body is read, and a read-only Token is refused (`http_api.rs:133-151`, `uploads.rs:67-69`). An upload belongs to its sender, one at a time, expires after an hour and is used up by the import (`uploads.rs:77-117, 172-207`). An import needs the Write Role where it goes, checked before the ZIP is read and again for each Page (`import/mod.rs:298-315, 492-496`; `tree.rs:275`).
- **Size.** An upload is held to `TURTLE_MAX_IMPORT_MB` by its announced length and as it arrives, and given up after 60 seconds without data (`uploads.rs:70-73, 93-97`; `http_api.rs:25, 157-161`). Each Attachment, from the editor or from an import, is held to `TURTLE_MAX_ATTACHMENT_MB` (`attachments.rs:116-122`, `import/mod.rs:241-254`).
- **Paths.** A name in a ZIP never becomes a path on disk: it is only a key and a title. Files are stored under the SHA-256 of their content or a random ID, written to a temporary file and renamed (`attachments.rs:321-331`, `uploads.rs:77-78`). Attachment names are cut to their last part and stripped of control characters (`attachments.rs:354-363`), and names in an export are made safe (`export.rs:363-390`).
- **XML.** The Confluence export is read with `quick-xml`, which reads no DTD and fetches no external entity; an unknown entity stays text (`confluence/dom.rs:79-88`).
- **Serving.** Only PNG, JPEG, GIF and WebP are shown in the browser; every other type, SVG and HTML included, is a download. Every Attachment is sent with `nosniff`, `Content-Security-Policy: sandbox`, `Cache-Control: private` and an RFC 8187 file name (`attachments.rs:366-381`, `main.rs:436-458`, `share_reader.rs:291-311`).
- **Profile pictures** are held to 10 MB and 12,000 pixels a side and re-encoded as a 256-pixel PNG, so nothing uploaded is sent back as it came (`profiles.rs:288-301, 373-403`).
- **PDF Export.** Typst sees only files in memory and reads nothing from disk or the network ([ADR-0012](adr/0012-pdfs-are-typeset-with-embedded-typst.md), `pdf/mod.rs:465-488`). Page content reaches it as JSON data, never as Typst markup, and only `https`, `http` and `mailto` links are kept (`pdf/mod.rs:384-391`, `pdf_export.rs:403-408`). Only images the caller can read are embedded (`pdf_export.rs:187-197`).
- **No fetching.** Neither an import nor the PDF Export fetches anything over the network; the server makes outbound requests only to the operator's Identity Provider (`oidc.rs`).

## ASVS 4.0.3 level 1

The requirements below apply to Turtle and were checked; the others were not, or concern the infrastructure around it. TLS (V9) is left to the reverse proxy in front of Turtle, which speaks plain HTTP. Requirements with a finding that is not yet public are left out, as the section below explains.

| Requirement | Result | Evidence or reason |
| --- | --- | --- |
| 2.1.1 Passwords of at least 12 characters | Fail | The minimum is 10 (`accounts.rs:188`). |
| 2.1.2 Passwords of 64 characters and more | Pass | Up to 1024 (`accounts.rs:190`). |
| 2.1.3 No truncation | Pass | The whole password is hashed (`accounts.rs:491-511`). |
| 2.1.4 Any printable Unicode | Pass | Never trimmed or restricted (`accounts.rs:434-442`). |
| 2.1.5 Change one's password | Partial | Only through a reset link (`members.rs:437-535`); a signed-in Member cannot change it directly. |
| 2.1.6 Changing needs the current password | N/A | There is no change of password while signed in. |
| 2.1.7 Breached passwords refused | Fail | Only the length is checked (`accounts.rs:434-442`). |
| 2.1.8 Strength meter | Fail | Only a hint in the web app. |
| 2.1.9 No composition rules | Pass | `accounts.rs:434-442`. |
| 2.1.10 No forced rotation | Pass | None. |
| 2.1.11 Pasting and password managers | Pass | Allowed, with `autocomplete` set. |
| 2.1.12 Showing the password | Fail | No way to show what was typed. |
| 2.2.1 Brute force | Pass | `attempts.rs:16-42`, `accounts.rs:338-342`. |
| 2.2.3 Told of a changed credential | Fail | No mail after a password reset (`members.rs:494-535`). |
| 2.3.1 Initial secrets random and expiring | Pass | `members.rs:74-77, 603-623`. |
| 2.4.1 Passwords salted and hashed | Pass | Argon2id (`accounts.rs:491-498`). |
| 2.5.1–2.5.4, 2.5.6 Recovery | Pass | Links from the public address, single use, expiring, stored as digests; no hints or questions; no shared accounts beyond a demo's, which is opt-in. |
| 3.1.1 No session token in a URL | Pass | Cookie and `Authorization` header only. |
| 3.2.1 New session token at sign-in | Pass | `accounts.rs:470-479`, `identity_provider.rs:448`. |
| 3.2.2 64 bits of entropy | Pass | 256 bits from the operating system (`accounts.rs:521-525`). |
| 3.3.1 Sign-out ends the session | Pass | The session is deleted on the server (`accounts.rs:373-389`). |
| 3.3.2 Re-authentication | Pass | 30 days, or 7 through an Identity Provider (`accounts.rs:193-198`). |
| 3.4.2 `HttpOnly` | Pass | `http_api.rs:378`, `share_reader.rs:332`. |
| 3.4.3 `SameSite` | Pass | `Strict` for the session, `Lax` and path-bound for a Share Link. |
| 3.4.5 Cookie path | Pass | `Path=/`, Turtle runs at the root; `/s/<secret>` for a Share Link. |
| 3.5.1 Revoking linked apps | Pass | `tokens.rs:352-375`, `store.rs:262-276`. |
| 3.5.2 Session tokens rather than static secrets | Partial | Tokens made by hand are static, by design, and may expire; OAuth tokens last an hour and are refreshed. |
| 3.5.3 Signed stateless tokens | N/A | Every token is opaque and looked up. |
| 3.7.1 A full session for sensitive operations | Pass | Browser-only operations (`ops/mod.rs:648-654`). |
| 4.1.1 Access checked on the server | Pass | The operation layer (`ops/mod.rs:640-659`). |
| 4.1.2 Callers cannot change what access depends on | Pass | The caller is read from the database on each request (`tokens.rs:433-482`, `permissions.rs:445-459`). |
| 4.1.5 Failing securely | Pass | No Role unless one is found (`permissions.rs:120-206`); operations change unless they say otherwise (`ops/mod.rs:693`). |
| 4.3.1 Multi-factor authentication for administration | Fail | Turtle has none of its own; signing in through an Identity Provider that requires it, with password sign-in off, gives it. |
| 5.2.1 Rich text cleaned | Pass | HTML in Markdown stays text (`markdown.rs:704-724`, `public_turtle.rs:310`). |
| 5.2.5 No template injection | Pass | Content reaches Typst as data (`pdf/mod.rs:384-391`). |
| 5.2.7 SVG and scriptable uploads | Pass | Never shown in the browser (`attachments.rs:366-381`). |
| 5.3.1 Output encoded for its context | Pass | `public_turtle.rs:364-377`; the web app uses no `{@html}`; search snippets are escaped (`share_reader.rs:249-255`). |
| 5.3.4 Parameterised queries | Pass | Values are always bound. |
| 5.3.10 XML injection | Pass | The sitemap escapes its addresses (`public_turtle.rs:84-90`). |
| 5.5.1, 5.5.3 Deserialisation | Pass | Into typed structures with serde. |
| 5.5.2 XML parsers | Pass | No DTD, no external entities (`confluence/dom.rs:79-88`). |
| 7.1.1 No credentials in logs | Pass | Only internal causes are logged. |
| 7.4.1 Generic error messages | Pass | `ops/mod.rs:528-535`. |
| 8.3.1 Sensitive data not in the query string | Pass | Tokens in headers, the token endpoint takes a form body. |
| 12.3.1–12.3.6 File names and paths | Pass | See "An uploaded file or an import archive". |
| 12.4.1 Files outside the web root | Pass | In the data directory, served only by handlers that check access. |
| 12.4.2 Malware scan | Fail | Not done. Files are never run by Turtle and are served as downloads in a sandbox; an operator who needs scanning can scan the data directory. |
| 12.5.1, 12.5.2 Serving files safely | Pass | `main.rs:436-458`. |
| 12.6.1 Server-side request forgery | Pass | Only the operator's Identity Provider is fetched. |
| 13.1.3 No secrets in API addresses | Pass | |
| 13.2.1, 13.2.2 Methods and schemas | Pass | Typed input per operation; the web app answers GET and HEAD only. |
| 14.4.1 Content type and character set | Pass | |
| 14.4.3 Content Security Policy | Fail | Only the share reader and Attachments send one; the web app and Public Turtle pages do not. |
| 14.4.4 `nosniff` | Partial | Attachments, pictures and the share reader only. |
| 14.4.5 HSTS | Fail | Left to the reverse proxy; Turtle sends none. |
| 14.4.6 `Referrer-Policy` | Partial | The share reader only. |
| 14.4.7 Framing | Partial | The share reader only. |
| 14.5.3 CORS | Pass | Only on the OAuth endpoints, which use no cookie (`oauth.rs:86-104`). |

## Findings

### Not yet public

Findings that someone could use against the latest Release are kept out of this document until a Release fixes them, as `SECURITY.md` asks of everyone. They are then added here.

### Fixed or to be fixed in the open

Each in its own pull request, referring to #258:

- **Security headers on every response** (14.4.4, 14.4.6, 14.4.7): `nosniff`, a `Referrer-Policy` and refusing to be framed, beside the share reader's own stricter policy.
- **Passwords of at least 12 characters** (2.1.1).
- **Search and Versions for read-only Tokens.** `search`, `list_versions`, `get_version` and `compare_versions` do not say they change nothing, so a read-only Token is refused them. That is safe but wrong.

### Open, with the reason

- **A Content Security Policy for the web app** (14.4.3). It needs the inline script in `web/index.html` moved or hashed and a check of every screen; it is worth doing after the headers above.
- **Breached passwords, a strength meter and showing the password** (2.1.7, 2.1.8, 2.1.12), **changing one's password while signed in** (2.1.5) and **a mail when it changes** (2.2.3). A password reset ends every session but leaves the Member's Tokens and connected apps working; it should end them too or say which are left.
- **Multi-factor authentication** (4.3.1) stays with the Identity Provider: Turtle's answer to it is signing in through one.
- **No malware scan** (12.4.2), for the reason in the table.
- **HSTS** (14.4.5) belongs to whatever terminates TLS. The documentation should tell operators to send it.
- **Share Link secrets are stored as they are**, not as digests like every other secret, because an Admin can copy a link's address again later. Anyone who can read the database can read Pages anyway.
- **Without `TURTLE_PUBLIC_URL`, addresses shown to readers are built from the request's Host**: the canonical link, `llms.txt` and the share reader's "Copy page" addresses (`public_turtle.rs:382-394`). They are escaped and not cached; set the public address.
- **Dependencies** are checked by Dependabot and the lints in `scripts/check.sh`, and were not audited further.

## Not reviewed

- `GET /healthz` (#256) and the new `turtle` commands (#257) were not merged when this review was done. Whoever builds them adds them to this document.
- The web app's own code beyond how it shows content, the reverse proxy, the container image and the hosting of a Turtle.
