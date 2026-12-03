# An Identity Provider only says who someone is; Turtle keeps its own accounts, sessions and Tokens

Organisations want their people to sign in to Turtle with the account they already have, and to stop needing a separate password. ADR-0010 made Turtle its own OAuth authorization server for Tokens and left single sign-on for later, as "a way to sign in to Turtle without changing who issues the Tokens". This is that: a Workspace may name one Identity Provider, which people sign in through over OpenID Connect, with the Authorization Code flow, PKCE, a `state` and a `nonce`, and Turtle as a confidential client.

The provider answers one question, who this is, through the ID token its token endpoint gives Turtle. Turtle checks that token with an established library (`jsonwebtoken`) against the provider's published keys, accepting only asymmetric algorithms the provider announces and only the configured issuer, its own client ID and the nonce it sent, and then throws away every token the provider gave it. It stores none and never calls the provider again for that person. Sessions, Tokens, connected apps and Turtle's own OAuth go on exactly as before: they belong to the account, however its owner signs in, and end when a Workspace Admin deactivates it in Turtle.

One installation serves one Workspace (ADR-0002), so there is one provider. Its connection is set through environment variables like SMTP, so the client secret is never in the database, an operation's output or a screen; the two choices a Workspace Admin makes, which email domains may join and whether Members may still use passwords, are Workspace settings in the app.

## Who gets in, and why the email rule is as it is

An account is linked to the provider's issuer and subject, never to an email address: the subject is the provider's own lasting name for the person, while addresses change and are reused. Linking by issuer and subject also leaves room for a second provider later without changing data.

The first time someone signs in, Turtle looks, in order, for an account already linked to them; an account with the same address, which it links; an open invitation for that address; and an allowed email domain, which makes them a new Member. Everyone else is refused. All but the first step trust the address in the ID token, so they need the provider to vouch for it with `email_verified: true`. Otherwise anyone able to set an address at the provider, such as a person in another tenant of a multi-tenant provider, could claim the account of a Member with that address. Microsoft Entra ID sends no `email_verified` at all, so a setting, off by default, trusts an address the provider says nothing about; it is safe only where the organisation itself controls every address, such as a single-tenant Entra application. An address the provider calls unverified is never trusted.

## When someone leaves

OpenID Connect gives the provider no way to tell Turtle that it disabled someone. A session started through the provider therefore lasts 7 days rather than 30, after which the person goes through the provider again, usually without typing anything, and someone disabled there cannot. Their Tokens keep working until a Workspace Admin deactivates them in Turtle, as before.

A Workspace Admin may turn off password sign-in for Members once the provider works, which a session started through the provider proves; Guests keep their passwords, as people outside the organisation whom its provider usually does not know. Without the provider's settings Turtle lets everyone use their password whatever was switched, so a Workspace whose provider is gone can always get back in.

## Considered Options

- **Turtle hands sign-in over to the provider entirely**, with the provider's tokens as Turtle's sessions. It would follow the provider's disabling at once, but every request would depend on the provider, and Tokens for Agents (ADR-0010) would need a second source of truth.
- **Linking accounts by email address.** Simpler, and what most people expect, but it lets whoever controls an address at the provider into the account that has it, and breaks when an address changes.
- **SAML or LDAP.** Both are older and harder to set up safely; every provider named in the issue speaks OpenID Connect.
- **The connection set up in the app.** Friendlier, but the client secret would live in the database and in operations, and a wrong setting could lock everyone out from inside the app.

## Consequences

- A Group that a Workspace Admin ties to a group at the provider follows the groups claim of the ID token, read at each sign-in like everything else in it (#178); Turtle never creates Groups from it. A token without the claim changes no Group, since Entra ID leaves the claim out for someone in many groups. A Member disabled at the provider is not deactivated in Turtle; #179 holds that.
- Signing out of Turtle does not sign out of the provider, and the provider cannot sign anyone out of Turtle.
- An account made through the provider has no password; a password reset gives it one, unless password sign-in for Members is off.
