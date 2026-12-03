Keys of the Identity Provider that tests start inside themselves, made for
the tests only and never used anywhere else: `rsa.pem` (RS256) and `ec.pem`
(ES256), whose public halves are in `jwks.json`, and `other-rsa.pem`, a key
the provider does not publish until a test rotates to `other-jwks.json`.
