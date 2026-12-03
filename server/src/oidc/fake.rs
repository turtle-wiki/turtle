//! An Identity Provider that a test starts inside itself, on a loopback
//! port: it serves a discovery document, its keys, an authorization
//! endpoint that signs in whoever the test says, and a token endpoint that
//! checks the client, the code and its PKCE verifier and gives an ID token,
//! which a test can have made wrong in one chosen way.
//!
//! The server's tests in `tests/oidc.rs` use it too, through `#[path]`, so
//! it uses nothing of Turtle's own.
#![allow(dead_code)]

use axum::extract::{Form, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

pub const CLIENT_ID: &str = "turtle-client";
pub const CLIENT_SECRET: &str = "s3cret-the-logs-never-see";

const RSA_KEY: &str = include_str!("../../tests/fixtures/oidc/rsa.pem");
const EC_KEY: &str = include_str!("../../tests/fixtures/oidc/ec.pem");
const OTHER_RSA_KEY: &str = include_str!("../../tests/fixtures/oidc/other-rsa.pem");
const KEYS: &str = include_str!("../../tests/fixtures/oidc/jwks.json");
const OTHER_KEYS: &str = include_str!("../../tests/fixtures/oidc/other-jwks.json");

/// Someone the provider signs in.
#[derive(Debug, Clone)]
pub struct Person {
    pub subject: String,
    pub email: Option<String>,
    /// `email_verified` as the token carries it; absent when `None`.
    pub email_verified: Option<Value>,
    pub name: Option<String>,
    /// Further claims its ID token carries, such as `groups`.
    pub claims: Vec<(String, Value)>,
}

impl Person {
    /// Someone whose address the provider vouches for.
    pub fn verified(subject: &str, email: &str, name: &str) -> Person {
        Person {
            subject: subject.into(),
            email: Some(email.into()),
            email_verified: Some(Value::Bool(true)),
            name: Some(name.into()),
            claims: Vec::new(),
        }
    }

    /// The same person, whose ID token also carries this claim.
    pub fn with_claim(mut self, name: &str, value: Value) -> Person {
        self.claims.push((name.into(), value));
        self
    }
}

/// One way an ID token can be wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flaw {
    None,
    /// Signed with a key the provider does not publish.
    ForeignKey,
    /// Its signature does not match its content.
    BrokenSignature,
    WrongIssuer,
    WrongAudience,
    WrongNonce,
    Expired,
    /// `alg: none`, without a signature.
    Unsigned,
    /// HS256 with the client secret as the key.
    Hs256,
    /// Signed with ES256 instead of RS256.
    Es256,
    /// Without a key ID.
    NoKeyId,
    /// The token endpoint answers 503 with a page, as a proxy in front of a
    /// provider that is down does.
    TokenEndpointDown,
}

#[derive(Debug)]
struct Issued {
    person: Person,
    nonce: String,
    challenge: String,
    redirect_uri: String,
    flaw: Flaw,
}

#[derive(Debug)]
struct Inner {
    issuer: String,
    /// Who the authorization endpoint signs in next, and how their token is made.
    next: Option<(Person, Flaw)>,
    codes: HashMap<String, Issued>,
    used_codes: HashSet<String>,
    /// The keys it publishes.
    keys: Value,
    /// Whether tokens are signed with the other RSA key, as after rotating.
    rotated: bool,
    key_fetches: usize,
    /// What the token endpoint was sent last, client secret included.
    token_requests: Vec<String>,
    /// The algorithms the discovery document announces.
    algorithms: Vec<String>,
}

/// A running fake provider. It stops with the test's runtime.
#[derive(Clone)]
pub struct FakeProvider {
    pub issuer: String,
    inner: Arc<Mutex<Inner>>,
}

impl FakeProvider {
    /// Starts the provider on a free loopback port.
    pub async fn start() -> FakeProvider {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("binding the fake provider");
        let issuer = format!("http://{}/realm", listener.local_addr().unwrap());
        let inner = Arc::new(Mutex::new(Inner {
            issuer: issuer.clone(),
            next: None,
            codes: HashMap::new(),
            used_codes: HashSet::new(),
            keys: serde_json::from_str(KEYS).unwrap(),
            rotated: false,
            key_fetches: 0,
            token_requests: Vec::new(),
            algorithms: vec!["RS256".into(), "ES256".into()],
        }));
        let app = Router::new()
            .route("/realm/.well-known/openid-configuration", get(discovery))
            .route("/realm/keys", get(keys))
            .route("/realm/authorize", get(authorize))
            .route("/realm/token", post(token))
            .with_state(inner.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        FakeProvider { issuer, inner }
    }

    /// Who the authorization endpoint signs in next.
    pub fn signs_in(&self, person: Person) {
        self.signs_in_with(person, Flaw::None);
    }

    /// Who the authorization endpoint signs in next, with their ID token
    /// made wrong this way.
    pub fn signs_in_with(&self, person: Person, flaw: Flaw) {
        self.inner.lock().unwrap().next = Some((person, flaw));
    }

    /// What the authorization endpoint does with a request: signs in the
    /// next person and returns where it sends the browser back to.
    pub fn authorize(&self, address: &str) -> String {
        let query = address.split_once('?').map(|(_, query)| query).unwrap_or_default();
        let parameters: HashMap<String, String> = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(name, value)| (name.to_string(), decode(value)))
            .collect();
        authorized(&self.inner, &parameters)
    }

    /// Publishes another key and signs with it from now on.
    pub fn rotate_keys(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.keys = serde_json::from_str(OTHER_KEYS).unwrap();
        inner.rotated = true;
    }

    /// How often its keys were fetched.
    pub fn key_fetches(&self) -> usize {
        self.inner.lock().unwrap().key_fetches
    }

    /// Every request the token endpoint received, as it arrived.
    pub fn token_requests(&self) -> Vec<String> {
        self.inner.lock().unwrap().token_requests.clone()
    }

    /// Announces only these algorithms in its discovery document.
    pub fn announces(&self, algorithms: &[&str]) {
        self.inner.lock().unwrap().algorithms = algorithms.iter().map(|alg| alg.to_string()).collect();
    }
}

async fn discovery(State(inner): State<Arc<Mutex<Inner>>>) -> Json<Value> {
    let inner = inner.lock().unwrap();
    let issuer = &inner.issuer;
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/keys"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": inner.algorithms,
        "token_endpoint_auth_methods_supported": ["client_secret_basic"],
        "code_challenge_methods_supported": ["S256"],
    }))
}

async fn keys(State(inner): State<Arc<Mutex<Inner>>>) -> Json<Value> {
    let mut inner = inner.lock().unwrap();
    inner.key_fetches += 1;
    Json(inner.keys.clone())
}

async fn authorize(State(inner): State<Arc<Mutex<Inner>>>, Query(parameters): Query<HashMap<String, String>>) -> Response {
    let back = authorized(&inner, &parameters);
    (StatusCode::SEE_OTHER, [(header::LOCATION, back)]).into_response()
}

fn authorized(inner: &Mutex<Inner>, parameters: &HashMap<String, String>) -> String {
    let mut inner = inner.lock().unwrap();
    let get = |name: &str| parameters.get(name).cloned().unwrap_or_default();
    assert_eq!(get("client_id"), CLIENT_ID);
    assert_eq!(get("response_type"), "code");
    assert_eq!(get("code_challenge_method"), "S256");
    assert!(get("scope").split(' ').any(|scope| scope == "openid"), "scope {:?}", get("scope"));
    let (person, flaw) = inner.next.clone().expect("the test said who signs in");
    let code = format!("code-{}", inner.codes.len() + inner.used_codes.len() + 1);
    let issued = Issued { person, nonce: get("nonce"), challenge: get("code_challenge"), redirect_uri: get("redirect_uri"), flaw };
    let redirect_uri = issued.redirect_uri.clone();
    inner.codes.insert(code.clone(), issued);
    format!("{redirect_uri}?code={code}&state={}", encode(&get("state")))
}

async fn token(State(inner): State<Arc<Mutex<Inner>>>, headers: HeaderMap, Form(form): Form<HashMap<String, String>>) -> Response {
    let mut inner = inner.lock().unwrap();
    let authorization = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()).unwrap_or_default();
    inner.token_requests.push(format!("{authorization} {form:?}"));
    let refuse = |error: &str| (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))).into_response();
    let expected = base64::engine::general_purpose::STANDARD.encode(format!("{CLIENT_ID}:{CLIENT_SECRET}"));
    if authorization != format!("Basic {expected}") {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "invalid_client" }))).into_response();
    }
    let get = |name: &str| form.get(name).cloned().unwrap_or_default();
    if get("grant_type") != "authorization_code" {
        return refuse("unsupported_grant_type");
    }
    let code = get("code");
    let Some(issued) = inner.codes.remove(&code) else {
        return refuse("invalid_grant");
    };
    inner.used_codes.insert(code);
    if issued.flaw == Flaw::TokenEndpointDown {
        return (StatusCode::SERVICE_UNAVAILABLE, "<html>Service Unavailable</html>").into_response();
    }
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(get("code_verifier").as_bytes()));
    if challenge != issued.challenge || get("redirect_uri") != issued.redirect_uri {
        return refuse("invalid_grant");
    }
    let id_token = id_token(&inner, &issued);
    Json(json!({ "access_token": "an-access-token", "token_type": "Bearer", "expires_in": 300, "id_token": id_token })).into_response()
}

fn id_token(inner: &Inner, issued: &Issued) -> String {
    let now = jsonwebtoken::get_current_timestamp() as i64;
    let flaw = issued.flaw;
    let mut claims = json!({
        "iss": if flaw == Flaw::WrongIssuer { format!("{}-other", inner.issuer) } else { inner.issuer.clone() },
        "aud": if flaw == Flaw::WrongAudience { "another-client" } else { CLIENT_ID },
        "sub": issued.person.subject,
        "iat": now,
        "exp": if flaw == Flaw::Expired { now - 3600 } else { now + 300 },
        "nonce": if flaw == Flaw::WrongNonce { "another-nonce".to_string() } else { issued.nonce.clone() },
    });
    let object = claims.as_object_mut().unwrap();
    if let Some(email) = &issued.person.email {
        object.insert("email".into(), json!(email));
    }
    if let Some(verified) = &issued.person.email_verified {
        object.insert("email_verified".into(), verified.clone());
    }
    if let Some(name) = &issued.person.name {
        object.insert("name".into(), json!(name));
    }
    for (name, value) in &issued.person.claims {
        object.insert(name.clone(), value.clone());
    }
    let base64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    match flaw {
        Flaw::Unsigned => {
            let header = base64.encode(r#"{"alg":"none","typ":"JWT"}"#);
            format!("{header}.{}.", base64.encode(claims.to_string()))
        }
        Flaw::Hs256 => {
            let mut header = Header::new(Algorithm::HS256);
            header.kid = Some("rsa-key".into());
            jsonwebtoken::encode(&header, &claims, &EncodingKey::from_secret(CLIENT_SECRET.as_bytes()).unwrap()).unwrap()
        }
        Flaw::Es256 => {
            let mut header = Header::new(Algorithm::ES256);
            header.kid = Some("ec-key".into());
            jsonwebtoken::encode(&header, &claims, &EncodingKey::from_ec_pem(EC_KEY.as_bytes()).unwrap()).unwrap()
        }
        _ => {
            let mut header = Header::new(Algorithm::RS256);
            let (kid, key) = match (flaw, inner.rotated) {
                (Flaw::ForeignKey, _) => ("rsa-key", OTHER_RSA_KEY),
                (_, true) => ("other-key", OTHER_RSA_KEY),
                (_, false) => ("rsa-key", RSA_KEY),
            };
            header.kid = (flaw != Flaw::NoKeyId).then(|| kid.to_string());
            let token = jsonwebtoken::encode(&header, &claims, &EncodingKey::from_rsa_pem(key.as_bytes()).unwrap()).unwrap();
            if flaw == Flaw::BrokenSignature {
                // The same signature over other claims.
                let (_, signature) = token.rsplit_once('.').unwrap();
                object_with_other_subject(&token, signature)
            } else {
                token
            }
        }
    }
}

/// A token whose claims name another subject but whose signature is that
/// of the original.
fn object_with_other_subject(token: &str, signature: &str) -> String {
    let base64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut parts = token.split('.');
    let header = parts.next().unwrap();
    let mut claims: Value = serde_json::from_slice(&base64.decode(parts.next().unwrap()).unwrap()).unwrap();
    claims["sub"] = json!("someone-else");
    format!("{header}.{}.{signature}", base64.encode(claims.to_string()))
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// Undoes %XX and `+` in a query value.
pub fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap();
                out.push(u8::from_str_radix(hex, 16).unwrap());
                index += 3;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).unwrap()
}
