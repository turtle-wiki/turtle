# An Identity Provider only says who someone is; Turtle keeps its own accounts, sessions and Tokens

Organisations want their people to sign in to Turtle with the account they already have, and to stop needing a separate password. ADR-0010 made Turtle its own OAuth authorization server for Tokens and left single sign-on for later, as "a way to sign in to Turtle without changing who issues the Tokens". This is that: a Workspace may name one Identity Provider, which people sign in through over OpenID Connect, with the Authorization Code flow, PKCE, a `state` and a `nonce`, and Turtle as a confidential client.

The provider answers one question, who this is, through the ID token its token endpoint gives Turtle. Turtle checks that token with an established library (`jsonwebtoken`) against the provider's published keys, accepting only asymmetric algorithms the provider announces and only the configured issuer, its own client ID and the nonce it sent, and then throws away every token the provider gave it. It stores none and never calls the provider again for that person. Sessions, Tokens, connected apps and Turtle's own OAuth go on exactly as before: they belong to the account, however its owner signs in, and end when a Workspace Admin deactivates it in Turtle.

One installation serves one Workspace (ADR-0002), so there is one provider. Its connection is set through environment variables like SMTP, so the client secret is never in the database, an operation's output or a screen; the two choices a Workspace Admin makes, which email domains may join and whether Members may still use passwords, are Workspace settings in the app.

## Who gets in, and why the email rule is as it is

An account is linked to the provider's issuer and subject, never to an email address: the subject is the provider's own lasting name for the person, while addresses change and are reused. Linking by issuer and subject also leaves room for a second provider later without changing data.

The first time someone signs in, Turtle looks, in order, for an account already linked to them; an account with the same address, which it links; an open invitation for that address; and an allowed email domain, which makes them a new Member. Everyone else is refused. All but the first step trust the address in the ID token, so they need the provider to vouch for it with `email_verified: true`. Otherwise anyone able to set an address at the provider, such as a person in another tenant of a multi-tenant provider, could claim the account of a Member with that address. Microsoft Entra ID sends no `email_verified` at all, so a setting, off by default, trusts an address the provider says nothing about; it is safe only where the organisation itself controls every address, such as a single-tenant Entra application. An address the provider calls unverified is never trusted.

## When someone leaves

OpenID Connect gives the provider no way to tell Turtle that it disabled someone. A session started through the provider therefore lasts 7 days rather than 30, after which the person goes through the provider again, usually without typing anything, and someone disabled there cannot.

Their Tokens and connected apps are no session and would go on until a Workspace Admin deactivated the account in Turtle. So a Workspace may make them need a recent sign-in (#179): a Workspace Admin sets, with the other sign-in settings, after how many days without a sign-in through the provider a Member's Tokens stop. Turtle remembers when each linked account last signed in through the provider, which is its own observation and nothing the provider gave it, and still never calls the provider. Someone disabled there cannot sign in, so their Tokens stop by themselves when the time is up; the organisation picks the time it can live with, since the Agents of someone on holiday stop as well. Nothing is set at first, and then nothing stops.

A stopped Token is not revoked. It works again the moment its Member signs in through the provider, and until then every use, through the HTTP API, MCP or a connected app renewing its access, is refused with a sentence saying why and what to do; a refused renewal uses nothing up. A refused use is no use, though, so a connected app stopped for 90 days ends like any connection unused that long. The rule holds for a Member linked to the provider that is set up. It does not hold for a Guest, whom the organisation's provider usually does not know, for a Member who never signed in through the provider, who has nothing to go stale, or for a standalone Agent, which is no person. A Member who also has a password and signs in with it gets a session but not their Tokens back: the rule asks what the provider says, and a password says nothing about that.

A Workspace Admin may turn off password sign-in for Members once the provider works, which a session started through the provider proves; Guests keep their passwords, as people outside the organisation whom its provider usually does not know. Without the provider's settings Turtle lets everyone use their password whatever was switched, so a Workspace whose provider is gone can always get back in. For the same reason no Token stops for want of a sign-in while the settings are gone: nobody could sign in through the provider to bring one back.

## Considered Options

- **Turtle hands sign-in over to the provider entirely**, with the provider's tokens as Turtle's sessions. It would follow the provider's disabling at once, but every request would depend on the provider, and Tokens for Agents (ADR-0010) would need a second source of truth.
- **Linking accounts by email address.** Simpler, and what most people expect, but it lets whoever controls an address at the provider into the account that has it, and breaks when an address changes.
- **SCIM, so the provider tells Turtle at once about everyone it disables.** The complete answer to someone leaving, and the largest: a new way in for the provider, with a credential of its own and set-up per provider, where needing a recent sign-in keeps the provider to the one question it answers. It can still be added beside it.
- **Revoking Tokens instead of stopping them.** Simpler to say, but the person back from a long absence would have to make every Token and connect every app again.
- **SAML or LDAP.** Both are older and harder to set up safely; every provider named in the issue speaks OpenID Connect.
- **The connection set up in the app.** Friendlier, but the client secret would live in the database and in operations, and a wrong setting could lock everyone out from inside the app.

## Consequences

- A Group that a Workspace Admin ties to a group at the provider follows the groups claim of the ID token, read at each sign-in like everything else in it (#178); Turtle never creates Groups from it. A token without the claim changes no Group, since Entra ID leaves the claim out for someone in many groups.
- Groups from the provider are as old as the Member's last sign-in through it whose ID token held the groups claim, and their Tokens act on them. Where Tokens need a recent sign-in, a Token never acts on Groups older than the time the Workspace set, as long as the provider sends the claim at every sign-in; a sign-in without it brings the Tokens back but leaves the Groups as an earlier one left them. Where Tokens do not need a recent sign-in, a Token acts on its Member's Groups until the account is deactivated.
- A Member disabled at the provider is not deactivated in Turtle: their account, Grants and Tokens stay, stopped, and a Workspace Admin still deactivates them to end it for good.
- Signing out of Turtle does not sign out of the provider, and the provider cannot sign anyone out of Turtle.
- An account made through the provider has no password; a password reset gives it one, unless password sign-in for Members is off.
