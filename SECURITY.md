# Security policy

## Reporting a vulnerability

Report a vulnerability privately through GitHub: open the repository's **Security** tab and choose **Report a vulnerability**. Only you and the maintainers see it.

Never report a vulnerability in a public issue, pull request or discussion. That tells everyone how to attack Turtle before a fix exists.

A good report says:

- which release of Turtle you found it in
- what an attacker can do with it, and what they need first (to be a Member, a Role, a link)
- the steps to reproduce it

## Locked out

Whoever can run commands on the server Turtle runs on can get back in when no Workspace Admin can sign in: print a password reset link, turn password sign-in for Members back on, or make a Member Workspace Admin, as [Getting back in](docs/settings.md#getting-back-in) describes. This adds no new risk: whoever can run commands there can read and change Turtle's database anyway. Each use is noted in `operator.log` in the data directory.

## Supported releases

While Turtle is below 1.0, only the latest release gets security fixes. A fix comes as a new release; upgrade to it.

## Security review

Turtle has not had an outside audit yet; one follows when it is funded (#144). Until then, we review it ourselves.

| When | At | Against | What |
| --- | --- | --- | --- |
| December 2026 | commit `14f2a7d` on `main`, which is Release 0.6.0 with the search syntax, find and replace and the PDF Export of a single Page added | [OWASP ASVS 4.0.3](https://github.com/OWASP/ASVS/tree/v4.0.3/4.0), level 1 | sign-in and sessions; Roles and Grants; Tokens, OAuth and MCP; signing in through an Identity Provider; Share Links and the Public Turtle; Attachments, uploads and imports; the PDF Export; the HTTP API's headers, request limits and protection from cross-site requests (#258) |

The [threat model](docs/threat-model.md) says who may attack what, what keeps each of them out, and the result for each requirement. A finding that someone could use against the latest Release is fixed in private and published only with the Release that fixes it, as for a report from outside.

## What happens after a report

1. A maintainer confirms that the report arrived within seven days.
2. We reproduce the problem and tell you whether we consider it a vulnerability, and how serious.
3. We fix it privately and publish a release with the fix. You hear before the release goes out.
4. Once the release is out, we publish a security advisory that describes the problem and names you, unless you would rather not be named.

Please keep the vulnerability to yourself until the advisory is published.
