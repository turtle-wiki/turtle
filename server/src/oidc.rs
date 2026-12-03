//! Signing in through the Workspace's Identity Provider over OpenID Connect
//! (ADR-0017): the Authorization Code flow with PKCE, a `state` and a
//! `nonce`, with Turtle as a confidential client. Turtle reads the ID token
//! the provider's token endpoint gives it, checks it with `jsonwebtoken`,
//! and throws the provider's tokens away; who gets in is decided by
//! `ops::identity_provider::admit`.
//!
//! The browser goes through two routes that are not operations: one that
//! starts signing in and one the provider sends it back to. The provider
//! sends it back from another site, which a `SameSite=Strict` cookie does
//! not come along with, so what ties the answer to the browser that asked is
//! a cookie of its own, `SameSite=Lax`, for one sign-in and ten minutes.
//!
//! Turtle asks the provider for its discovery document and keys only when
//! someone signs in, so a provider that is down never keeps Turtle from
//! starting. It talks only to the issuer's discovery document and the
//! endpoints it names, with a timeout, and never logs the client secret, a
//! code or a token.

use crate::ops::identity_provider::{self, ProviderIdentity, ProviderSettings, Refusal};
use crate::ops::Core;
use crate::public_url::PublicUrl;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use base64::Engine;
use jsonwebtoken::jwk::{Jwk, PublicKeyUse};
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the provider sends the browser back to, under the public URL. It
/// is registered at the provider, so it never changes.
pub const CALLBACK_PATH: &str = "/oidc/callback";

/// The cookie that ties the provider's answer to the browser that asked.
const PENDING_COOKIE: &str = "turtle_oidc";

/// How long someone has at the provider before signing in must start again.
const PENDING_LIFETIME: Duration = Duration::from_secs(10 * 60);

/// How many sign-ins may be under way at once, so that starting endless
/// ones cannot fill Turtle's memory. Past it the oldest is dropped rather
/// than a new one refused, so that whoever starts endless sign-ins cannot
/// keep everyone else from signing in.
const MOST_PENDING: usize = 10_000;

/// How long a request to the provider may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// The largest answer read from the provider.
const LARGEST_ANSWER: u64 = 1024 * 1024;

/// How long the discovery document is kept before it is read again.
const DISCOVERY_KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// Keys are fetched again when a token names one Turtle does not know, but
/// not more often than this.
const KEYS_REFETCH_INTERVAL: Duration = Duration::from_secs(60);

/// How far the provider's clock may be off when a token's times are checked.
const CLOCK_SKEW: u64 = 60;

/// The asymmetric algorithms an ID token may be signed with. Never `none`,
/// which `jsonwebtoken` cannot even read, and never `HS*`, which would
/// make the client secret a signing key.
const ACCEPTED_ALGORITHMS: [Algorithm; 9] = [
    Algorithm::RS256,
    Algorithm::RS384,
    Algorithm::RS512,
    Algorithm::PS256,
    Algorithm::PS384,
    Algorithm::PS512,
    Algorithm::ES256,
    Algorithm::ES384,
    Algorithm::EdDSA,
];

/// What `TURTLE_OIDC_*` say.
#[derive(Clone)]
pub struct OidcSettings {
    pub issuer: String,
    pub client_id: String,
    client_secret: String,
    pub name: String,
    pub trust_email_without_verified: bool,
    /// The ID token claim listing someone's groups at the provider.
    pub groups_claim: Option<String>,
    /// Scopes asked for besides `openid email profile`, such as `groups`.
    pub extra_scopes: Vec<String>,
}

/// Leaves the client secret out, so it cannot reach a log by accident.
impl fmt::Debug for OidcSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OidcSettings")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field("name", &self.name)
            .field("trust_email_without_verified", &self.trust_email_without_verified)
            .field("groups_claim", &self.groups_claim)
            .field("extra_scopes", &self.extra_scopes)
            .finish_non_exhaustive()
    }
}

impl OidcSettings {
    /// What deciding who gets in needs to know.
    pub fn for_ops(&self) -> ProviderSettings {
        ProviderSettings {
            name: self.name.clone(),
            issuer: self.issuer.clone(),
            trust_email_without_verified: self.trust_email_without_verified,
            groups_claim: self.groups_claim.clone(),
        }
    }

    /// The scopes asked for: always `openid email profile`, then the extra
    /// ones, each once.
    fn scope(&self) -> String {
        let mut scopes = BASE_SCOPES.to_vec();
        for scope in &self.extra_scopes {
            if !scopes.contains(&scope.as_str()) {
                scopes.push(scope);
            }
        }
        scopes.join(" ")
    }
}

/// The scopes Turtle always asks for.
const BASE_SCOPES: [&str; 3] = ["openid", "email", "profile"];

/// The values of the `TURTLE_OIDC_*` settings, as written.
#[derive(Debug, Default, Clone)]
pub struct OidcEnv {
    pub issuer: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub name: Option<String>,
    pub trust_email_without_verified: Option<String>,
    pub groups_claim: Option<String>,
    pub extra_scopes: Option<String>,
}

impl OidcEnv {
    pub fn from_environment() -> OidcEnv {
        let read = |name: &str| std::env::var(name).ok();
        OidcEnv {
            issuer: read("TURTLE_OIDC_ISSUER"),
            client_id: read("TURTLE_OIDC_CLIENT_ID"),
            client_secret: read("TURTLE_OIDC_CLIENT_SECRET"),
            name: read("TURTLE_OIDC_NAME"),
            trust_email_without_verified: read("TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED"),
            groups_claim: read("TURTLE_OIDC_GROUPS_CLAIM"),
            extra_scopes: read("TURTLE_OIDC_EXTRA_SCOPES"),
        }
    }
}

/// What the button says when `TURTLE_OIDC_NAME` does not.
pub const DEFAULT_NAME: &str = "single sign-on";

/// Reads the OIDC settings. Signing in through a provider is offered when
/// the issuer, client ID and client secret are all set; setting only some
/// is a mistake, and so is a provider without `TURTLE_PUBLIC_URL`, since the
/// address the provider sends people back to is registered there. A setting
/// of nothing but spaces counts as unset.
pub fn from_settings(env: &OidcEnv, public_url: Option<&PublicUrl>) -> anyhow::Result<Option<OidcSettings>> {
    let set = |value: &Option<String>| value.as_deref().map(str::trim).filter(|value| !value.is_empty()).map(String::from);
    let (issuer, client_id, client_secret) = (set(&env.issuer), set(&env.client_id), set(&env.client_secret));
    let (name, trust) = (set(&env.name), set(&env.trust_email_without_verified));
    let (groups_claim, extra_scopes) = (set(&env.groups_claim), set(&env.extra_scopes));
    let (issuer, client_id, client_secret) = match (issuer, client_id, client_secret) {
        (Some(issuer), Some(client_id), Some(client_secret)) => (issuer, client_id, client_secret),
        (None, None, None) => {
            if name.is_some() || trust.is_some() || groups_claim.is_some() || extra_scopes.is_some() {
                anyhow::bail!(
                    "TURTLE_OIDC_NAME, TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED, TURTLE_OIDC_GROUPS_CLAIM and TURTLE_OIDC_EXTRA_SCOPES need TURTLE_OIDC_ISSUER, TURTLE_OIDC_CLIENT_ID and TURTLE_OIDC_CLIENT_SECRET"
                );
            }
            return Ok(None);
        }
        (issuer, client_id, client_secret) => {
            let missing: Vec<&str> = [
                (issuer.is_none(), "TURTLE_OIDC_ISSUER"),
                (client_id.is_none(), "TURTLE_OIDC_CLIENT_ID"),
                (client_secret.is_none(), "TURTLE_OIDC_CLIENT_SECRET"),
            ]
            .into_iter()
            .filter_map(|(missing, name)| missing.then_some(name))
            .collect();
            anyhow::bail!("Signing in through an identity provider also needs {}", missing.join(" and "));
        }
    };
    check_issuer(&issuer)?;
    if public_url.is_none() {
        anyhow::bail!(
            "Signing in through an identity provider needs TURTLE_PUBLIC_URL: the provider sends people back to {CALLBACK_PATH} under it"
        );
    }
    let trust_email_without_verified = match trust.as_deref() {
        None | Some("false") => false,
        Some("true") => true,
        Some(other) => anyhow::bail!("TURTLE_OIDC_TRUST_EMAIL_WITHOUT_VERIFIED must be true or false, not {other:?}"),
    };
    if let Some(claim) = &groups_claim {
        if claim.chars().any(|c| c.is_whitespace() || c.is_control()) {
            anyhow::bail!("TURTLE_OIDC_GROUPS_CLAIM must be the name of one claim, such as groups, not {claim:?}");
        }
        if CLAIMS_READ_OTHERWISE.contains(&claim.as_str()) {
            anyhow::bail!("TURTLE_OIDC_GROUPS_CLAIM must name the claim that lists groups, such as groups, not {claim:?}");
        }
    }
    let extra_scopes: Vec<String> = extra_scopes.as_deref().unwrap_or_default().split_whitespace().map(String::from).collect();
    // RFC 6749, 3.3: a scope is printable ASCII without `"` or `\`.
    if let Some(bad) = extra_scopes.iter().find(|scope| !scope.chars().all(|c| c.is_ascii_graphic() && c != '"' && c != '\\')) {
        anyhow::bail!("TURTLE_OIDC_EXTRA_SCOPES must be scopes separated by spaces, such as groups, and {bad:?} is not one");
    }
    Ok(Some(OidcSettings {
        issuer,
        client_id,
        client_secret,
        name: name.unwrap_or_else(|| DEFAULT_NAME.into()),
        trust_email_without_verified,
        groups_claim,
        extra_scopes,
    }))
}

/// The issuer must be an https address, or http on a loopback address for
/// tests and trying Turtle by hand, without a query or fragment.
fn check_issuer(issuer: &str) -> anyhow::Result<()> {
    let refuse = || {
        anyhow::anyhow!(
            "TURTLE_OIDC_ISSUER must be the https address of the identity provider's issuer, such as https://login.example.org/realms/staff, not {issuer:?}"
        )
    };
    if issuer.contains(['?', '#']) || issuer.chars().any(char::is_whitespace) {
        return Err(refuse());
    }
    if let Some(rest) = issuer.strip_prefix("https://") {
        return if host_of(rest).is_some() { Ok(()) } else { Err(refuse()) };
    }
    match issuer.strip_prefix("http://").and_then(host_of) {
        Some(host) if is_loopback(&host) => Ok(()),
        _ => Err(refuse()),
    }
}

/// Whether an endpoint the discovery document names may be used: https, or
/// http on a loopback address when the issuer is one too.
fn usable_endpoint(issuer: &str, endpoint: &str) -> bool {
    // An address that is not ASCII cannot be sent as a redirect's Location.
    if !endpoint.is_ascii() || endpoint.contains('#') || endpoint.chars().any(char::is_whitespace) {
        return false;
    }
    if let Some(rest) = endpoint.strip_prefix("https://") {
        return host_of(rest).is_some();
    }
    issuer.starts_with("http://")
        && endpoint.strip_prefix("http://").and_then(host_of).is_some_and(|host| is_loopback(&host))
}

/// The host of the part of an address after its scheme, without port or brackets.
fn host_of(rest: &str) -> Option<String> {
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains('@') {
        return None;
    }
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split_once(']')?.0,
        None => authority.split(':').next()?,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|address| address.is_loopback())
}

/// The provider's discovery document, as far as Turtle reads it.
#[derive(Debug, Clone, Deserialize)]
struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
    #[serde(default)]
    id_token_signing_alg_values_supported: Option<Vec<String>>,
    #[serde(default)]
    token_endpoint_auth_methods_supported: Option<Vec<String>>,
}

/// A sign-in under way: what Turtle sent the provider, to check its answer by.
struct Pending {
    state: String,
    nonce: String,
    code_verifier: String,
    return_to: String,
    started: Instant,
}

/// The keys the provider signs with, as last fetched.
#[derive(Default)]
struct Keys {
    keys: Vec<Jwk>,
    fetched: Option<Instant>,
}

/// Why signing in through the provider did not work, for the sign-in screen
/// to say what to do next. What exactly failed is logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The sign-in was not under way in this browser, or its `state` did
    /// not match: started in another window, too long ago, or forged.
    Again,
    /// The person turned the provider down, or the provider refused them.
    Cancelled,
    /// Turtle could not reach the provider.
    Unreachable,
    /// The provider's answer was not one Turtle accepts.
    Failed,
    NoAccount,
    UnverifiedEmail,
    Deactivated,
    AddressTaken,
}

impl Problem {
    /// The code the sign-in screen knows the sentence for.
    pub fn code(self) -> &'static str {
        match self {
            Problem::Again => "again",
            Problem::Cancelled => "cancelled",
            Problem::Unreachable => "unreachable",
            Problem::Failed => "failed",
            Problem::NoAccount => "no_account",
            Problem::UnverifiedEmail => "unverified_email",
            Problem::Deactivated => "deactivated",
            Problem::AddressTaken => "address_taken",
        }
    }
}

/// A failure, with what to log about it. It never holds a secret, a code or
/// a token.
#[derive(Debug)]
pub struct Failure {
    pub problem: Problem,
    pub logged: String,
}

impl Failure {
    fn new(problem: Problem, logged: impl Into<String>) -> Failure {
        Failure { problem, logged: logged.into() }
    }
}

/// The Identity Provider as Turtle talks to it.
pub struct Provider {
    settings: OidcSettings,
    redirect_uri: String,
    /// Whether Turtle is reached over https, so its cookie is `Secure`.
    secure: bool,
    agent: ureq::Agent,
    discovery: Mutex<Option<(Discovery, Instant)>>,
    keys: Mutex<Keys>,
    pending: Mutex<HashMap<String, Pending>>,
}

impl Provider {
    pub fn new(settings: OidcSettings, public_url: &PublicUrl) -> Provider {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            // Only the endpoints the discovery document names are asked.
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into();
        Provider {
            settings,
            redirect_uri: format!("{public_url}{CALLBACK_PATH}"),
            secure: public_url.as_str().starts_with("https://"),
            agent,
            discovery: Mutex::new(None),
            keys: Mutex::new(Keys::default()),
            pending: Mutex::new(HashMap::new()),
        }
    }

    /// Starts signing in: remembers what to check the answer by, under a new
    /// secret for the browser's cookie, and returns that secret and the
    /// provider's address to send the browser to.
    pub fn begin(&self, return_to: &str) -> Result<(String, String), Failure> {
        let discovery = self.discovery()?;
        let secret = random_text(32)?;
        let state = random_text(32)?;
        let nonce = random_text(32)?;
        let code_verifier = random_text(32)?;
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));
        let address = with_query(
            &discovery.authorization_endpoint,
            &[
                ("response_type", "code"),
                ("client_id", &self.settings.client_id),
                ("redirect_uri", &self.redirect_uri),
                ("scope", &self.settings.scope()),
                ("state", &state),
                ("nonce", &nonce),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
        );
        let mut pending = self.pending.lock().unwrap();
        pending.retain(|_, sign_in| sign_in.started.elapsed() < PENDING_LIFETIME);
        if pending.len() >= MOST_PENDING {
            let oldest = pending.iter().min_by_key(|(_, sign_in)| sign_in.started).map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                pending.remove(&oldest);
            }
        }
        let started = Instant::now();
        pending.insert(digest(&secret), Pending { state, nonce, code_verifier, return_to: return_to.into(), started });
        Ok((secret, address))
    }

    /// Takes the provider's answer: the sign-in under way in this browser,
    /// which is used up either way, must match its `state`; the code is then
    /// exchanged for an ID token, which is checked. Returns who the provider
    /// says this is and where they were going.
    pub fn finish(&self, cookie: Option<&str>, answer: &Answer) -> Result<(ProviderIdentity, String), Failure> {
        let pending = cookie.and_then(|secret| self.pending.lock().unwrap().remove(&digest(secret)));
        let Some(pending) = pending.filter(|pending| pending.started.elapsed() < PENDING_LIFETIME) else {
            return Err(Failure::new(Problem::Again, "no sign-in was under way in this browser, or it took too long"));
        };
        if answer.state.as_deref() != Some(pending.state.as_str()) {
            return Err(Failure::new(Problem::Again, "the state in the answer is not the one sent"));
        }
        if let Some(error) = &answer.error {
            let problem = if error == "access_denied" { Problem::Cancelled } else { Problem::Failed };
            return Err(Failure::new(problem, format!("the provider answered with the error {:?}", printable(error))));
        }
        let Some(code) = answer.code.as_deref().filter(|code| !code.is_empty()) else {
            return Err(Failure::new(Problem::Failed, "the provider's answer has no code"));
        };
        let id_token = self.exchange(code, &pending.code_verifier)?;
        let identity = self.check_id_token(&id_token, &pending.nonce)?;
        Ok((identity, pending.return_to))
    }

    /// The discovery document, read when first needed and kept for a day.
    fn discovery(&self) -> Result<Discovery, Failure> {
        if let Some((discovery, read)) = &*self.discovery.lock().unwrap() {
            if read.elapsed() < DISCOVERY_KEPT_FOR {
                return Ok(discovery.clone());
            }
        }
        let address = format!("{}/.well-known/openid-configuration", self.settings.issuer.trim_end_matches('/'));
        let discovery: Discovery = self.get_json(&address, "the discovery document")?;
        // The document must be the issuer's own (OpenID Connect Discovery, 4.3).
        if discovery.issuer != self.settings.issuer {
            return Err(Failure::new(
                Problem::Failed,
                format!(
                    "the discovery document names the issuer {:?}, not TURTLE_OIDC_ISSUER {:?}",
                    printable(&discovery.issuer),
                    self.settings.issuer
                ),
            ));
        }
        for (name, endpoint) in [
            ("authorization_endpoint", &discovery.authorization_endpoint),
            ("token_endpoint", &discovery.token_endpoint),
            ("jwks_uri", &discovery.jwks_uri),
        ] {
            if !usable_endpoint(&self.settings.issuer, endpoint) {
                return Err(Failure::new(Problem::Failed, format!("the discovery document's {name} is not an https address")));
            }
        }
        *self.discovery.lock().unwrap() = Some((discovery.clone(), Instant::now()));
        Ok(discovery)
    }

    fn get_json<T: serde::de::DeserializeOwned>(&self, address: &str, what: &str) -> Result<T, Failure> {
        let unreachable = |error: ureq::Error| Failure::new(Problem::Unreachable, format!("reading {what} at {address} failed: {error}"));
        let mut response = self.agent.get(address).header("Accept", "application/json").call().map_err(unreachable)?;
        if !response.status().is_success() {
            return Err(Failure::new(Problem::Unreachable, format!("{address} answered {} for {what}", response.status())));
        }
        response
            .body_mut()
            .with_config()
            .limit(LARGEST_ANSWER)
            .read_json()
            .map_err(|error| Failure::new(Problem::Failed, format!("{what} at {address} is not what OpenID Connect describes: {error}")))
    }

    /// Exchanges the code at the token endpoint and returns the ID token.
    /// The access token and anything else in the answer are thrown away.
    fn exchange(&self, code: &str, code_verifier: &str) -> Result<String, Failure> {
        let discovery = self.discovery()?;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", self.redirect_uri.as_str()),
            ("code_verifier", code_verifier),
        ];
        let request = self.agent.post(&discovery.token_endpoint).header("Accept", "application/json");
        // HTTP Basic is the default (OpenID Connect Core, 9); a provider that
        // announces only client_secret_post gets the secret in the form.
        let methods = discovery.token_endpoint_auth_methods_supported.as_deref().unwrap_or_default();
        let in_form = !methods.is_empty()
            && !methods.iter().any(|method| method == "client_secret_basic")
            && methods.iter().any(|method| method == "client_secret_post");
        let sent = if in_form {
            let mut form = form.to_vec();
            form.push(("client_id", &self.settings.client_id));
            form.push(("client_secret", &self.settings.client_secret));
            request.send_form(form)
        } else {
            // RFC 6749, 2.3.1: each part form-encoded before it is joined.
            let credentials = format!("{}:{}", form_encoded(&self.settings.client_id), form_encoded(&self.settings.client_secret));
            let basic = base64::engine::general_purpose::STANDARD.encode(credentials);
            request.header("Authorization", format!("Basic {basic}")).send_form(form)
        };
        let mut response =
            sent.map_err(|error| Failure::new(Problem::Unreachable, format!("calling the token endpoint failed: {error}")))?;
        let status = response.status();
        if status.is_server_error() {
            // A provider that is down often answers with a page, not JSON.
            return Err(Failure::new(Problem::Unreachable, format!("the token endpoint answered {status}")));
        }
        let answer: serde_json::Value = response.body_mut().with_config().limit(LARGEST_ANSWER).read_json().map_err(|error| {
            Failure::new(Problem::Failed, format!("the token endpoint answered {status} with something other than JSON: {error}"))
        })?;
        if !status.is_success() {
            // An error answer holds no token; its error code says what failed.
            let error = answer.get("error").and_then(|error| error.as_str()).unwrap_or("none given");
            return Err(Failure::new(
                Problem::Failed,
                format!("the token endpoint answered {status} with the error {:?}", printable(error)),
            ));
        }
        answer
            .get("id_token")
            .and_then(|token| token.as_str())
            .map(String::from)
            .ok_or_else(|| Failure::new(Problem::Failed, "the token endpoint's answer has no id_token"))
    }

    /// Checks an ID token as OpenID Connect Core 3.1.3.7 asks: signed with an
    /// asymmetric algorithm the provider announces, by one of its keys; from
    /// exactly the configured issuer, for Turtle's client ID, not expired,
    /// and carrying the nonce Turtle sent.
    pub fn check_id_token(&self, token: &str, nonce: &str) -> Result<ProviderIdentity, Failure> {
        let refused = |why: String| Failure::new(Problem::Failed, format!("the ID token was refused: {why}"));
        let header = jsonwebtoken::decode_header(token).map_err(|error| refused(format!("its header is unreadable: {error}")))?;
        if !ACCEPTED_ALGORITHMS.contains(&header.alg) {
            return Err(refused(format!("it is signed with {:?}, which is not an asymmetric algorithm", header.alg)));
        }
        let discovery = self.discovery()?;
        if let Some(announced) = &discovery.id_token_signing_alg_values_supported {
            if !announced.iter().any(|alg| alg.parse::<Algorithm>().ok() == Some(header.alg)) {
                return Err(refused(format!("it is signed with {:?}, which the provider does not announce", header.alg)));
            }
        }
        let key = self.key_for(&discovery, header.kid.as_deref(), header.alg)?;
        let key = DecodingKey::from_jwk(&key).map_err(|error| refused(format!("the provider's key is unusable: {error}")))?;
        let mut validation = Validation::new(header.alg);
        validation.set_issuer(&[&self.settings.issuer]);
        validation.set_audience(&[&self.settings.client_id]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.leeway = CLOCK_SKEW;
        validation.validate_nbf = true;
        let claims = jsonwebtoken::decode::<Claims>(token, &key, &validation)
            .map_err(|error| refused(error.to_string()))?
            .claims;
        if claims.nonce.as_deref() != Some(nonce) {
            return Err(refused("its nonce is not the one sent".into()));
        }
        // With several audiences, the token must be meant for Turtle (3.1.3.7, 4 and 5).
        if matches!(&claims.aud, serde_json::Value::Array(audiences) if audiences.len() > 1)
            && claims.azp.as_deref() != Some(self.settings.client_id.as_str())
        {
            return Err(refused("it names several audiences but is not authorized for Turtle".into()));
        }
        if claims.sub.is_empty() {
            return Err(refused("its subject is empty".into()));
        }
        let groups = self.settings.groups_claim.as_deref().and_then(|claim| claims.groups(claim));
        Ok(ProviderIdentity {
            issuer: self.settings.issuer.clone(),
            email_verified: claims.email_verified(),
            name: claims.name(),
            groups,
            subject: claims.sub,
            email: claims.email,
        })
    }

    /// The provider's key a token names, fetched again when it is unknown,
    /// but not more than once a minute. A token without a key ID may use
    /// the provider's only key for its algorithm.
    fn key_for(&self, discovery: &Discovery, kid: Option<&str>, alg: Algorithm) -> Result<Jwk, Failure> {
        let mut keys = self.keys.lock().unwrap();
        let mut fetched_now = false;
        loop {
            if let Some(key) = matching_key(&keys.keys, kid, alg) {
                return Ok(key.clone());
            }
            let may_fetch = !fetched_now && keys.fetched.is_none_or(|fetched| fetched.elapsed() >= KEYS_REFETCH_INTERVAL);
            if !may_fetch {
                return Err(Failure::new(Problem::Failed, "the ID token names a key the provider does not publish"));
            }
            let set: KeySet = self.get_json(&discovery.jwks_uri, "the provider's keys")?;
            // A key Turtle cannot read, such as one for encryption, is skipped.
            keys.keys = set.keys.into_iter().filter_map(|key| serde_json::from_value::<Jwk>(key).ok()).collect();
            keys.fetched = Some(Instant::now());
            fetched_now = true;
        }
    }
}

/// A key set as published, read key by key.
#[derive(Deserialize)]
struct KeySet {
    keys: Vec<serde_json::Value>,
}

fn matching_key<'a>(keys: &'a [Jwk], kid: Option<&str>, alg: Algorithm) -> Option<&'a Jwk> {
    let for_signing = |key: &&Jwk| !matches!(key.common.public_key_use, Some(PublicKeyUse::Encryption));
    match kid {
        Some(kid) => keys.iter().filter(for_signing).find(|key| key.common.key_id.as_deref() == Some(kid)),
        None => {
            let family = alg.family();
            let mut fitting = keys.iter().filter(for_signing).filter(|key| {
                DecodingKey::from_jwk(key).is_ok_and(|decoding| decoding.family() == family)
            });
            let only = fitting.next();
            if fitting.next().is_some() { None } else { only }
        }
    }
}

/// The claims Turtle reads for something else than groups.
const CLAIMS_READ_OTHERWISE: [&str; 14] = [
    "iss",
    "sub",
    "aud",
    "exp",
    "iat",
    "nbf",
    "azp",
    "nonce",
    "email",
    "email_verified",
    "name",
    "given_name",
    "family_name",
    "preferred_username",
];

/// The claims of an ID token Turtle reads.
#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    aud: serde_json::Value,
    #[serde(default)]
    azp: Option<String>,
    #[serde(default)]
    nonce: Option<String>,
    #[serde(default)]
    email: Option<String>,
    /// A boolean, though some providers send it as a string.
    #[serde(default)]
    email_verified: Option<serde_json::Value>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    given_name: Option<String>,
    #[serde(default)]
    family_name: Option<String>,
    #[serde(default)]
    preferred_username: Option<String>,
    /// Every other claim, among them the one listing groups.
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

impl Claims {
    fn email_verified(&self) -> Option<bool> {
        match self.email_verified.as_ref()? {
            serde_json::Value::Bool(verified) => Some(*verified),
            serde_json::Value::String(verified) => Some(verified == "true"),
            // Anything else vouches for nothing.
            _ => Some(false),
        }
    }

    /// What the groups claim lists: a list of strings, or a single string.
    /// A claim that is missing, `null` or of another kind lists nothing,
    /// which leaves someone's Groups as they are; strings in a list are
    /// kept and anything else in it is skipped.
    fn groups(&self, claim: &str) -> Option<Vec<String>> {
        match self.other.get(claim)? {
            serde_json::Value::String(group) => Some(vec![group.clone()]),
            serde_json::Value::Array(groups) => {
                Some(groups.iter().filter_map(|group| group.as_str()).map(String::from).collect())
            }
            _ => None,
        }
    }

    /// The person's name: `name`, else their given and family names, else
    /// the name they sign in with.
    fn name(&self) -> Option<String> {
        let given_and_family = [self.given_name.as_deref(), self.family_name.as_deref()]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        [self.name.clone(), Some(given_and_family), self.preferred_username.clone()]
            .into_iter()
            .flatten()
            .map(|name| name.trim().to_string())
            .find(|name| !name.is_empty())
    }
}

/// The provider's answer as it arrives at the callback.
#[derive(Debug, Default, Deserialize)]
pub struct Answer {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// A value from outside, shortened and stripped of anything that is not
/// plain text, for a log line.
fn printable(value: &str) -> String {
    value.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(100).collect()
}

fn random_text(bytes: usize) -> Result<String, Failure> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|error| Failure::new(Problem::Failed, format!("no randomness available: {error}")))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buffer))
}

fn digest(secret: &str) -> String {
    Sha256::digest(secret.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Every byte but letters, digits and `-._~` as %XX, as a form or query
/// value carries it.
fn form_encoded(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// An address with these query parameters added to any it has.
fn with_query(address: &str, parameters: &[(&str, &str)]) -> String {
    let query: Vec<String> = parameters.iter().map(|(name, value)| format!("{name}={}", form_encoded(value))).collect();
    let separator = if address.contains('?') { '&' } else { '?' };
    format!("{address}{separator}{}", query.join("&"))
}

/// Where someone may be sent after signing in: a path inside this Turtle,
/// never another site. Anything else lands on the start screen.
pub fn return_path(asked: Option<&str>) -> String {
    let inside = asked.filter(|path| {
        path.starts_with('/')
            && !path.starts_with("//")
            && !path.starts_with("/\\")
            && path.len() <= 2048
            // Only ASCII can go into a redirect's Location; a browser's own paths are percent-encoded.
            && path.is_ascii()
            && !path.chars().any(|c| c.is_control() || c == '\\')
    });
    inside.unwrap_or("/").to_string()
}

/// Where the sign-in screen is, saying what went wrong.
fn sign_in_screen(problem: Problem) -> String {
    format!("/sign-in?problem={}", problem.code())
}

struct Routes {
    core: Arc<Core>,
    provider: Arc<Provider>,
}

/// The two routes the browser goes through, or none without a provider.
pub fn router(core: Arc<Core>, provider: Option<Arc<Provider>>) -> Router {
    let Some(provider) = provider.filter(|_| core.identity_provider().is_some()) else { return Router::new() };
    Router::new()
        .route(identity_provider::START_PATH, get(start))
        .route(CALLBACK_PATH, get(callback))
        .with_state(Arc::new(Routes { core, provider }))
}

#[derive(Deserialize)]
struct StartQuery {
    return_to: Option<String>,
}

/// A redirect that no cache keeps.
fn see_other(location: &str) -> Response {
    let mut response = StatusCode::SEE_OTHER.into_response();
    let headers = response.headers_mut();
    if let Ok(location) = HeaderValue::from_str(location) {
        headers.insert(header::LOCATION, location);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn pending_cookie(routes: &Routes, value: &str, max_age: u64) -> HeaderValue {
    let secure = if routes.provider.secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{PENDING_COOKIE}={value}; Path=/oidc; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    ))
    .expect("the cookie is plain text")
}

fn log(failure: &Failure) {
    eprintln!("signing in through the identity provider failed: {}", failure.logged);
}

async fn start(State(routes): State<Arc<Routes>>, Query(query): Query<StartQuery>) -> Response {
    let return_to = return_path(query.return_to.as_deref());
    let provider = routes.provider.clone();
    let begun = tokio::task::spawn_blocking(move || provider.begin(&return_to)).await;
    match begun {
        Ok(Ok((secret, address))) => {
            let mut response = see_other(&address);
            let cookie = pending_cookie(&routes, &secret, PENDING_LIFETIME.as_secs());
            response.headers_mut().insert(header::SET_COOKIE, cookie);
            response
        }
        Ok(Err(failure)) => {
            log(&failure);
            see_other(&sign_in_screen(failure.problem))
        }
        Err(error) => {
            eprintln!("starting to sign in through the identity provider panicked: {error}");
            see_other(&sign_in_screen(Problem::Failed))
        }
    }
}

async fn callback(State(routes): State<Arc<Routes>>, Query(answer): Query<Answer>, headers: HeaderMap) -> Response {
    let cookie = cookie_value(&headers, PENDING_COOKIE);
    let provider = routes.provider.clone();
    let core = routes.core.clone();
    let done = tokio::task::spawn_blocking(move || {
        let (identity, return_to) = provider.finish(cookie.as_deref(), &answer)?;
        match identity_provider::admit(&core, identity) {
            Ok(admitted) => Ok((admitted, return_to)),
            Err(refusal) => Err(refused(refusal)),
        }
    })
    .await;
    let mut response = match done {
        Ok(Ok((admitted, return_to))) => {
            let mut response = see_other(&return_to);
            let lifetime = crate::ops::accounts::PROVIDER_SESSION_LIFETIME;
            response.headers_mut().append(header::SET_COOKIE, crate::http_api::session_cookie(&admitted.session_secret, lifetime));
            response
        }
        Ok(Err(failure)) => {
            log(&failure);
            see_other(&sign_in_screen(failure.problem))
        }
        Err(error) => {
            eprintln!("signing in through the identity provider panicked: {error}");
            see_other(&sign_in_screen(Problem::Failed))
        }
    };
    // The sign-in under way is used up, whatever came of it.
    response.headers_mut().append(header::SET_COOKIE, pending_cookie(&routes, "", 0));
    response
}

/// Why someone the provider vouched for did not get in, as a failure.
fn refused(refusal: Refusal) -> Failure {
    match refusal {
        Refusal::NoAccount => Failure::new(Problem::NoAccount, "no account, invitation or allowed email domain fits this person"),
        Refusal::UnverifiedEmail => Failure::new(
            Problem::UnverifiedEmail,
            "nobody is linked to this person and the provider does not vouch for their email address",
        ),
        Refusal::Deactivated => Failure::new(Problem::Deactivated, "the account is deactivated"),
        Refusal::AddressTaken => {
            Failure::new(Problem::AddressTaken, "the email address belongs to an account linked to someone else at the provider")
        }
        Refusal::Failed(error) => {
            let logged = match &error {
                crate::ops::OpError::Internal(cause) => format!("{cause:#}"),
                other => other.message().to_string(),
            };
            Failure::new(Problem::Failed, logged)
        }
    }
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(found, _)| *found == name)
        .map(|(_, value)| value.to_string())
}

#[cfg(test)]
pub mod fake;

#[cfg(test)]
mod tests;
