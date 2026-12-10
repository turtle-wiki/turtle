# Signing in through an Identity Provider

People can sign in to Turtle with their organisation's account, through an Identity Provider that speaks OpenID Connect: Microsoft Entra ID, Google, Keycloak, Authentik and others. The provider only says who someone is; Turtle keeps its own accounts, sessions and Tokens ([ADR-0017](adr/0017-an-identity-provider-only-says-who-someone-is.md)). A Workspace has one provider. A demo offers none.

## What to set up

At the provider, register Turtle as a web application, a confidential client with a client secret, using the Authorization Code flow. Its redirect address, also called the callback or reply URL, is:

```
<TURTLE_PUBLIC_URL>/oidc/callback
```

such as `https://turtle.example.org/oidc/callback`. Turtle asks for the scopes `openid email profile`, and any named in `TURTLE_OIDC_EXTRA_SCOPES`.

Then start Turtle with these settings ([all settings](settings.md)):

| Setting | Example | Meaning |
| --- | --- | --- |
| `TURTLE_PUBLIC_URL` | `https://turtle.example.org` | Needed: the redirect address is under it. |
| `TURTLE_OIDC_ISSUER` | `https://login.example.org/realms/staff` | The provider's issuer, exactly as its ID tokens name it, trailing slash and all. Turtle reads `<issuer>/.well-known/openid-configuration`. |
| `TURTLE_OIDC_CLIENT_ID` | `turtle` | Turtle's client ID at the provider. |
| `TURTLE_OIDC_CLIENT_SECRET` | | Turtle's client secret at the provider. Turtle shows it nowhere and never logs it. |
| `TURTLE_OIDC_NAME` | `Acme ID` | What the button says after "Sign in with". `single sign-on` if unset. |
| `TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED` | `false` | Only for a provider that never says whether an address is verified; see below. |
| `TURTLE_OIDC_GROUPS_CLAIM` | `groups` | The claim listing people's groups, so Groups can follow the provider; see [Groups from the Identity Provider](#groups-from-the-identity-provider). |
| `TURTLE_OIDC_EXTRA_SCOPES` | `groups` | Scopes to ask for besides `openid email profile`. |

Turtle refuses to start, saying why, when only some of these are set, when `TURTLE_PUBLIC_URL` is missing, or when the issuer is not an `https` address. Plain `http` is accepted only on a loopback address, for trying it out. Turtle asks the provider for nothing until someone signs in, so it starts while the provider is down, and passwords keep working meanwhile.

The sign-in screen then shows **Sign in with …**, and so does the screen an invitation link opens.

## Who gets in

The first time someone signs in through the provider, Turtle looks for, in this order:

1. an account already linked to them at the provider;
2. an account, Member or Guest, with the same email address: it is linked to them, and a Guest stays a Guest;
3. an open invitation for that address, as a Member or as a Guest: it is accepted, with the name the provider gives and no password;
4. an address in one of the **email domains that may join**: a new Member is created, with a Personal Area;
5. otherwise nobody: they are told to ask a Workspace Admin for an invitation.

A Workspace Admin sets the email domains under **Settings › Signing in**; there are none at first. Only the domain itself counts, not domains beneath it.

From then on the account is found by the provider's own identifier for the person, not by the address. When the provider later gives them another address that no other account has, Turtle takes it.

Steps 2 to 4 rely on the email address, so Turtle uses it only when the provider vouches for it with `email_verified: true`. Otherwise someone who can choose their address at the provider could take over the account that has it. A provider that never sends `email_verified`, such as Microsoft Entra ID, is trusted only with `TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED=true`. Set it only when your organisation controls every address the provider hands out, as in a single-tenant application. An address the provider calls unverified is never used. Without a trusted address, only someone already linked gets in.

## Passwords

An account created through the provider has no password; a password reset gives it one.

Once signing in through the provider works, a Workspace Admin can turn off **password sign-in for Members** under **Settings › Signing in**. Members then sign in only through the provider: their passwords are refused like wrong ones, and password resets do nothing for them. Guests keep signing in with their passwords, since they are outside the organisation and its provider usually does not know them. A Guest the provider does know may use either. Members' passwords are kept, so turning it on again works as before. Sessions Members already started with a password are not ended by turning it off.

It can be turned off only in a session that was itself started through the provider, which shows that it works.

## Sessions and Tokens

A session started through the provider lasts 7 days, rather than 30 for a password. After that the person goes through the provider again, usually without typing anything. Signing out of Turtle does not sign out of the provider.

Tokens and connected apps belong to the account, however its owner signs in. They keep working until the account is deactivated in Turtle, unless the Workspace makes them need a recent sign-in.

### Tokens that need a recent sign-in

Under **Settings › Signing in**, a Workspace Admin can set after how many days without a sign-in through the provider a Member's Tokens and connected apps stop, from 1 to 3650. Nothing is set at first, and then they never stop.

- A stopped Token or connected app is refused, through the HTTP API and MCP, with a sentence that says why and what to do. A connected app cannot renew its access meanwhile. Nothing is revoked: everything works again as soon as the Member signs in to Turtle through the provider, and signing in with a password does not bring it back. A connected app that stays stopped, and so unused, for 90 days ends like any connected app unused that long, and has to be connected again.
- The Member sees it under **Settings › AI and apps**, with a button to sign in; a Workspace Admin sees it under **AI and apps** in the Workspace section of Settings.
- It holds for Members who have signed in through the provider. Guests, Members who never signed in through it and standalone Agents are not affected.
- Setting it stops at once the Tokens of every Member whose last sign-in through the provider is older than the days set. For someone who signed in through the provider before Turtle counted this, the time counts from the newest session they started through it that Turtle still knows, else from when their account was linked.
- Choose the days with absences in mind: the Agents of someone on a long holiday stop too, until that person signs in again.
- Without the `TURTLE_OIDC_*` settings nothing stops, whatever was set, and Turtle says so in its log at start.

## When someone leaves the organisation

The provider cannot tell Turtle that it disabled someone. Once the provider has disabled them they cannot sign in through it again, nor with a password while password sign-in for Members is off. A session they already have keeps going: up to 7 days if they started it through the provider, up to 30 if they started it with a password. Their Tokens and connected apps keep working, unless the Workspace has set [after how many days without a sign-in they stop](#tokens-that-need-a-recent-sign-in): then they stop by themselves when that time is up. To end all of it at once, deactivate them in Turtle under **Settings › Members**.

## Groups from the Identity Provider

A Group can be filled from the provider instead of by hand. Turtle reads the groups someone is in from their ID token each time they sign in through the provider, and puts them into, or takes them out of, the Groups tied to those groups.

Set `TURTLE_OIDC_GROUPS_CLAIM` to the claim that lists a person's groups, commonly `groups`. Some providers send it only when asked for a scope; name that scope in `TURTLE_OIDC_EXTRA_SCOPES`. Without `TURTLE_OIDC_GROUPS_CLAIM`, Turtle reads no groups and no Group can be tied.

Then a Workspace Admin opens **Groups**, creates the Groups that matter for the wiki and ties each to one group at the provider, by the provider's name or ID for it, pasted exactly as the ID token lists it. Turtle never creates a Group from what the provider sends, and ignores and stores no group that no Group is tied to.

- When someone signs in through the provider, they are put into every tied Group whose group their token lists, and taken out of every tied Group it does not list. Upper and lower case count. Groups that are not tied are never changed.
- The Members of a tied Group are not changed by hand. Untying the Group keeps its Members, and from then on they are changed by hand again.
- Two Groups cannot be tied to the same group.
- Tying a Group that already has Members keeps them until each of them next signs in through the provider.
- A Guest is never put into a Group, even when their token lists one. Signing in with a password changes no Group.
- Access through a tied Group follows who is in it at once, for sessions and Tokens alike.

**A token without the claim changes nothing**, and Turtle logs a line saying so. Microsoft Entra ID leaves the claim out for someone in more than 200 groups; taking that for "in no group" would take their access away by mistake. A claim that is there and empty means in no group. The claim may be a list or a single value.

### What it cannot do

- A change at the provider reaches Turtle only when the person next signs in through it: at the latest when their session ends, after 7 days. Someone who never signs in again keeps their Groups, and with them what their Tokens reach, until a Workspace Admin deactivates them under **Settings › Members**. Where [Tokens need a recent sign-in](#tokens-that-need-a-recent-sign-in), their Tokens stop after the days set, so no Token acts on Groups older than that.
- Turtle never asks the provider about anyone outside a sign-in.
- Google sends no groups in its ID tokens, so with Google every Group is filled by hand.

### Microsoft Entra ID

1. In the app registration, under **Token configuration**, choose **Add groups claim**, tick **Security groups** (or **Groups assigned to the application**, which keeps the list short), and under **ID** keep **Group ID**.
2. Start Turtle with `TURTLE_OIDC_GROUPS_CLAIM=groups`.
3. Tie each Group to the group's **Object ID**, which the Entra admin center shows under **Groups › All groups**. Entra ID sends IDs, not names.

For someone in more than 200 groups, Entra ID leaves the claim out of the ID token and Turtle leaves their Groups as they are. Choosing **Groups assigned to the application** and assigning only the groups Turtle needs avoids that.

### Keycloak

1. In the realm, under **Client scopes**, create a scope `groups`. Under its **Mappers**, add a mapper **by configuration** of type **Group Membership**, with the token claim name `groups`, **Add to ID token** on and **Full group path** off, so the claim holds group names such as `platform-team`.
2. Add the scope to the `turtle` client under **Client scopes**, as **Default**, or as **Optional** together with `TURTLE_OIDC_EXTRA_SCOPES=groups`.
3. Start Turtle with `TURTLE_OIDC_GROUPS_CLAIM=groups`, and tie each Group to the group's name as **Groups** shows it.

### Authentik

1. Authentik's `profile` scope already sends a `groups` claim with the names of the user's groups.
2. Start Turtle with `TURTLE_OIDC_GROUPS_CLAIM=groups`, and tie each Group to the group's name as **Directory › Groups** shows it.

## Getting back in without the provider

Start Turtle without the `TURTLE_OIDC_*` settings. Everyone, Members included, then signs in with their password, whatever was switched, and Turtle says so when it starts. A Member without a password, or one who has forgotten it, gets a reset link from a Workspace Admin, or by mail when Turtle sends mail.

## Step by step

### Microsoft Entra ID

1. In the Entra admin center, under **App registrations**, choose **New registration**. Name it Turtle, choose **Accounts in this organizational directory only** (single tenant), and add a **Web** redirect URI: `https://turtle.example.org/oidc/callback`.
2. Under **Certificates & secrets**, create a client secret and copy its value.
3. Under **Token configuration**, add the optional claim `email` to the ID token, so the token carries the address.
4. Start Turtle with:

   ```
   TURTLE_OIDC_ISSUER=https://login.microsoftonline.com/<Directory (tenant) ID>/v2.0
   TURTLE_OIDC_CLIENT_ID=<Application (client) ID>
   TURTLE_OIDC_CLIENT_SECRET=<the secret's value>
   TURTLE_OIDC_NAME=Microsoft
   TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED=true
   ```

Entra ID sends no `email_verified`, hence the last line. It is safe for a single-tenant application whose addresses your organisation controls. Do not set it for a multi-tenant one.

### Google

1. In the Google Cloud console, under **APIs & Services › Credentials**, create an **OAuth client ID** of type **Web application**, with the authorized redirect URI `https://turtle.example.org/oidc/callback`. Set up the consent screen first if asked; for Google Workspace, make it **Internal**.
2. Start Turtle with:

   ```
   TURTLE_OIDC_ISSUER=https://accounts.google.com
   TURTLE_OIDC_CLIENT_ID=<client ID>
   TURTLE_OIDC_CLIENT_SECRET=<client secret>
   TURTLE_OIDC_NAME=Google
   ```

Google says whether each address is verified, so leave `TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED` unset. Allow your Google Workspace domain under **Email domains that may join** if everyone in it may join.

### Keycloak

1. In the realm, under **Clients**, create a client of type **OpenID Connect** with the client ID `turtle`. Turn on **Client authentication** and the **Standard flow**, and add the valid redirect URI `https://turtle.example.org/oidc/callback`.
2. Copy the client secret from the **Credentials** tab.
3. Start Turtle with:

   ```
   TURTLE_OIDC_ISSUER=https://keycloak.example.org/realms/<realm>
   TURTLE_OIDC_CLIENT_ID=turtle
   TURTLE_OIDC_CLIENT_SECRET=<client secret>
   TURTLE_OIDC_NAME=Keycloak
   ```

Keycloak sends each user's **Email verified** flag. Only users for whom it is on are linked by address or let in by domain.

### Authentik

1. Under **Applications › Providers**, create an **OAuth2/OpenID Provider** with client type **Confidential** and the redirect URI `https://turtle.example.org/oidc/callback`, and give it the scopes `openid`, `email` and `profile`. Then create an application for it, with the slug `turtle`.
2. Copy the provider's client ID and client secret.
3. Start Turtle with:

   ```
   TURTLE_OIDC_ISSUER=https://authentik.example.org/application/o/turtle/
   TURTLE_OIDC_CLIENT_ID=<client ID>
   TURTLE_OIDC_CLIENT_SECRET=<client secret>
   TURTLE_OIDC_NAME=Authentik
   ```

Authentik's issuer ends in a slash; keep it. Check what its `email` scope mapping sends as `email_verified`. If sign-in says the provider has not confirmed the address, make the mapping vouch for addresses your organisation controls.
