//! Signing in through an Identity Provider over OpenID Connect, tested from
//! the outside against the real server and a provider the test starts
//! itself: the browser's way through Turtle's two routes and the provider,
//! what Turtle starts with, and what it never shows.
#![cfg(unix)]

mod support;

#[path = "../src/oidc/fake.rs"]
mod fake;

use fake::{decode, FakeProvider, Person, CLIENT_ID, CLIENT_SECRET};
use serde_json::{json, Value};
use std::net::SocketAddr;
use support::{http, TestServer};

const PUBLIC_URL: &str = "http://turtle.test";

fn settings(issuer: &str) -> Vec<(&'static str, String)> {
    vec![
        ("TURTLE_PUBLIC_URL", PUBLIC_URL.into()),
        ("TURTLE_OIDC_ISSUER", issuer.into()),
        ("TURTLE_OIDC_CLIENT_ID", CLIENT_ID.into()),
        ("TURTLE_OIDC_CLIENT_SECRET", CLIENT_SECRET.into()),
        ("TURTLE_OIDC_NAME", "Example ID".into()),
    ]
}

async fn start(issuer: &str, more: &[(&'static str, String)]) -> TestServer {
    let mut env = settings(issuer);
    env.extend(more.iter().cloned());
    let env: Vec<(&str, &str)> = env.iter().map(|(name, value)| (*name, value.as_str())).collect();
    TestServer::start_with_env(&env).await
}

async fn get(addr: SocketAddr, path: &str, cookie: Option<&str>) -> http::Response {
    let headers: Vec<(&str, &str)> = cookie.map(|cookie| ("Cookie", cookie)).into_iter().collect();
    http::request(addr, "GET", path, &headers, "").await
}

async fn anonymous_session(server: &TestServer) -> Value {
    let response =
        http::request(server.addr(), "POST", "/api/get_session", &[("Content-Type", "application/json")], "{}").await;
    serde_json::from_str(&response.body).unwrap()
}

/// The `name=value` of each cookie a response sets, with its attributes.
fn cookies(response: &http::Response) -> Vec<String> {
    response
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, value)| value.clone())
        .collect()
}

fn cookie_named<'a>(set: &'a [String], name: &str) -> Option<&'a String> {
    set.iter().find(|cookie| cookie.starts_with(&format!("{name}=")))
}

fn location(response: &http::Response) -> String {
    assert_eq!(response.status, 303, "{response:?}");
    response.header("location").expect("a redirect says where to").to_string()
}

/// What happens to a browser that starts signing in, going to `return_to`
/// afterwards, and is signed in by the provider as `person`: Turtle's
/// answer at the callback.
async fn sign_in_through(server: &TestServer, provider: &FakeProvider, person: Person, return_to: &str) -> http::Response {
    provider.signs_in(person);
    let started = get(server.addr(), &format!("/oidc/start?return_to={}", encode(return_to)), None).await;
    let to_provider = location(&started);
    let pending = cookie_named(&cookies(&started), "turtle_oidc").expect("starting sets a cookie of its own").clone();
    assert!(pending.contains("HttpOnly") && pending.contains("SameSite=Lax") && pending.contains("Path=/oidc"), "{pending}");
    let pending = pending.split(';').next().unwrap().to_string();

    let (provider_addr, path) = split_address(&to_provider);
    let back = location(&get(provider_addr, &path, None).await);
    let callback = back.strip_prefix(PUBLIC_URL).expect("the provider sends the browser back to Turtle");
    assert!(callback.starts_with("/oidc/callback?"), "{callback}");
    get(server.addr(), callback, Some(&pending)).await
}

/// The address and path of an http URL.
fn split_address(url: &str) -> (SocketAddr, String) {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    (host.parse().unwrap(), format!("/{path}"))
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn ada() -> Person {
    Person::verified("subject-ada", "ada@example.org", "Ada Lovelace")
}

#[tokio::test]
async fn a_member_signs_in_through_the_provider_and_arrives_back_on_the_consent_page_of_an_app() {
    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[]).await;
    server.sign_up().await;
    assert_eq!(
        anonymous_session(&server).await["identity_provider"],
        json!({ "name": "Example ID", "start_address": "/oidc/start", "member_password_sign_in": true })
    );

    let consent = "/authorize?client_id=app&state=xyz";
    let answer = sign_in_through(&server, &provider, ada(), consent).await;

    assert_eq!(location(&answer), consent);
    let set = cookies(&answer);
    let session = cookie_named(&set, "turtle_session").expect("a session is started");
    assert!(session.contains("SameSite=Strict") && session.contains("HttpOnly"), "{session}");
    assert!(session.contains(&format!("Max-Age={}", 7 * 24 * 60 * 60)), "{session}");
    let pending = cookie_named(&set, "turtle_oidc").expect("the sign-in under way is cleared");
    assert!(pending.contains("Max-Age=0"), "{pending}");

    let ada = server.member_with_cookie(session.split(';').next().unwrap());
    let signed_in = ada.call("get_session", json!({})).await;
    assert_eq!(signed_in["member"]["email"], "ada@example.org");
    assert_eq!(ada.call("get_sign_in_settings", json!({})).await["signed_in_through_provider"], true);
    server.stop().await;
}

#[tokio::test]
async fn an_address_outside_this_turtle_is_not_followed_after_signing_in() {
    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[]).await;
    server.sign_up().await;
    for elsewhere in ["https://evil.example.org/", "//evil.example.org/"] {
        let answer = sign_in_through(&server, &provider, ada(), elsewhere).await;
        assert_eq!(location(&answer), "/", "{elsewhere}");
    }
    server.stop().await;
}

#[tokio::test]
async fn someone_turtle_does_not_know_is_sent_back_to_the_sign_in_screen_without_a_session() {
    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[]).await;
    server.sign_up().await;

    let stranger = Person::verified("subject-eve", "eve@example.org", "Eve");
    let answer = sign_in_through(&server, &provider, stranger, "/").await;

    assert_eq!(location(&answer), "/sign-in?problem=no_account");
    assert!(cookie_named(&cookies(&answer), "turtle_session").is_none());
    server.stop().await;
    assert!(server.logged().await.iter().any(|line| line.contains("no account, invitation or allowed email domain")));
}

#[tokio::test]
async fn an_answer_without_the_browsers_cookie_is_refused() {
    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[]).await;
    server.sign_up().await;
    provider.signs_in(ada());
    let started = get(server.addr(), "/oidc/start", None).await;
    let (provider_addr, path) = split_address(&location(&started));
    let back = location(&get(provider_addr, &path, None).await);

    let answer = get(server.addr(), back.strip_prefix(PUBLIC_URL).unwrap(), None).await;

    assert_eq!(location(&answer), "/sign-in?problem=again");
    assert!(cookie_named(&cookies(&answer), "turtle_session").is_none());
    server.stop().await;
}

#[tokio::test]
async fn turtle_starts_while_the_provider_is_unreachable_and_passwords_work_meanwhile() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let issuer = format!("http://{}/realm", listener.local_addr().unwrap());
    drop(listener);
    let mut server = start(&issuer, &[]).await;

    server.sign_up().await;
    server.sign_in().await;
    let started = get(server.addr(), "/oidc/start", None).await;
    assert_eq!(location(&started), "/sign-in?problem=unreachable");
    server.stop().await;
}

#[tokio::test]
async fn a_demo_offers_no_provider() {
    let provider = FakeProvider::start().await;
    let demo = [("TURTLE_DEMO_EMAIL", "demo@example.org".to_string()), ("TURTLE_DEMO_PASSWORD", "try turtle now".to_string())];
    let mut server = start(&provider.issuer, &demo).await;

    assert!(anonymous_session(&server).await.get("identity_provider").is_none());
    let started = get(server.addr(), "/oidc/start", None).await;
    assert_ne!(started.status, 303, "nobody is sent to the provider");
    server.stop().await;
}

#[tokio::test]
async fn the_client_secret_appears_in_no_operation_output_and_no_log_line() {
    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[]).await;
    let admin = server.sign_up().await;
    sign_in_through(&server, &provider, ada(), "/").await;
    sign_in_through(&server, &provider, Person::verified("subject-eve", "eve@example.org", "Eve"), "/").await;

    let mut seen = vec![anonymous_session(&server).await.to_string()];
    for operation in ["get_session", "get_sign_in_settings", "describe_connecting"] {
        seen.push(admin.call(operation, json!({})).await.to_string());
    }
    server.stop().await;
    seen.extend(server.logged().await);
    for text in seen {
        assert!(!text.contains(CLIENT_SECRET), "{text}");
        assert!(!text.contains("code-"), "no code is logged either: {text}");
    }
    assert!(provider.token_requests().iter().any(|request| request.contains("Basic ")), "the secret went to the provider");
}

#[tokio::test]
async fn without_the_provider_settings_passwords_work_for_everyone_whatever_was_switched() {
    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[]).await;
    server.sign_up().await;
    let answer = sign_in_through(&server, &provider, ada(), "/").await;
    let cookie = cookie_named(&cookies(&answer), "turtle_session").unwrap().split(';').next().unwrap().to_string();
    let admin = server.member_with_cookie(&cookie);
    admin.call("set_member_password_sign_in", json!({ "on": false })).await;
    let refused = http::request(
        server.addr(),
        "POST",
        "/api/sign_in",
        &[("Content-Type", "application/json")],
        &json!({ "email": "ada@example.org", "password": "correct horse battery" }).to_string(),
    )
    .await;
    assert_eq!(refused.status, 403, "{}", refused.body);

    server.forget_env();
    server.restart().await;

    server.sign_in().await;
    server.stop().await;
    assert!(server.logged().await.iter().any(|line| line.contains("Password sign-in for Members is turned off")));
}

#[tokio::test]
async fn turtle_refuses_to_start_with_incomplete_or_unsafe_provider_settings() {
    let without_public_url = TestServer::refuses_to_start_with_env(&[
        ("TURTLE_OIDC_ISSUER", "https://id.example.org"),
        ("TURTLE_OIDC_CLIENT_ID", CLIENT_ID),
        ("TURTLE_OIDC_CLIENT_SECRET", CLIENT_SECRET),
    ])
    .await;
    assert!(without_public_url.contains("TURTLE_PUBLIC_URL"), "{without_public_url}");

    let without_secret = TestServer::refuses_to_start_with_env(&[
        ("TURTLE_PUBLIC_URL", PUBLIC_URL),
        ("TURTLE_OIDC_ISSUER", "https://id.example.org"),
        ("TURTLE_OIDC_CLIENT_ID", CLIENT_ID),
    ])
    .await;
    assert!(without_secret.contains("TURTLE_OIDC_CLIENT_SECRET"), "{without_secret}");

    let plain_http = TestServer::refuses_to_start_with_env(&[
        ("TURTLE_PUBLIC_URL", PUBLIC_URL),
        ("TURTLE_OIDC_ISSUER", "http://id.example.org"),
        ("TURTLE_OIDC_CLIENT_ID", CLIENT_ID),
        ("TURTLE_OIDC_CLIENT_SECRET", CLIENT_SECRET),
    ])
    .await;
    assert!(plain_http.contains("TURTLE_OIDC_ISSUER"), "{plain_http}");
    assert!(!plain_http.contains(CLIENT_SECRET));
}

/// The `name=value` of the session cookie an answer at the callback starts.
fn session_of(answer: &http::Response) -> String {
    cookie_named(&cookies(answer), "turtle_session").expect("a session is started").split(';').next().unwrap().to_string()
}

/// What `token` reaches of the Area, as an HTTP status.
async fn token_reaches(server: &TestServer, token: &str, area_id: &str) -> u16 {
    let bearer = format!("Bearer {token}");
    let headers = [("Content-Type", "application/json"), ("Authorization", bearer.as_str())];
    http::request(server.addr(), "POST", "/api/get_area", &headers, &json!({ "id": area_id }).to_string()).await.status
}

#[tokio::test]
async fn a_group_tied_to_the_provider_follows_the_groups_claim_at_each_sign_in_tokens_included() {
    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[("TURTLE_OIDC_GROUPS_CLAIM", "groups".into())]).await;
    let admin = server.sign_up().await;
    admin.call("set_allowed_email_domains", json!({ "domains": ["example.org"] })).await;
    assert_eq!(admin.call("list_groups", json!({})).await["identity_provider"], "Example ID");
    let platform = admin.call("create_group", json!({ "name": "Platform" })).await;
    let tied = admin.call("tie_group", json!({ "id": platform["id"], "provider_group": "platform-team" })).await;
    assert_eq!(tied["provider_group"], "platform-team");
    let area = admin.call("create_area", json!({ "name": "Engineering" })).await;
    let holder = json!({ "kind": "group", "group_id": platform["id"] });
    admin.call("set_grant", json!({ "area_id": area["id"], "holder": holder, "role": "read" })).await;
    let area_id = area["id"].as_str().unwrap();
    let grace = || Person::verified("subject-grace", "grace@example.org", "Grace Hopper");

    let answer = sign_in_through(&server, &provider, grace().with_claim("groups", json!(["platform-team", "everyone"])), "/").await;
    let grace_session = server.member_with_cookie(&session_of(&answer));
    let token = grace_session.call("create_token", json!({ "name": "Notes", "read_only": true })).await;
    let token = token["value"].as_str().unwrap().to_string();
    assert_eq!(token_reaches(&server, &token, area_id).await, 200);
    let members = admin.call("get_group", json!({ "id": platform["id"] })).await["members"].clone();
    assert_eq!(members.as_array().unwrap().len(), 1, "{members}");

    // A token without the claim leaves her where she is.
    sign_in_through(&server, &provider, grace(), "/").await;
    assert_eq!(token_reaches(&server, &token, area_id).await, 200);

    sign_in_through(&server, &provider, grace().with_claim("groups", json!("everyone")), "/").await;
    assert_ne!(token_reaches(&server, &token, area_id).await, 200, "the Token she made before reaches nothing the Group gave");
    assert_eq!(admin.call("get_group", json!({ "id": platform["id"] })).await["members"], json!([]));

    server.stop().await;
    assert!(server.logged().await.iter().any(|line| line.contains("holds no groups claim")));
}

/// Makes every sign-in through the provider this Turtle remembers `days`
/// older, as if that long had passed. The server must be stopped.
fn let_days_pass_since_the_sign_ins(server: &TestServer, days: i64) {
    let db = rusqlite::Connection::open(server.data_dir().join("turtle.db")).unwrap();
    db.execute("UPDATE provider_links SET last_sign_in_at = last_sign_in_at - ?1", [days * 24 * 60 * 60]).unwrap();
}

async fn post_form(server: &TestServer, path: &str, form: &str) -> http::Response {
    http::request(server.addr(), "POST", path, &[("Content-Type", "application/x-www-form-urlencoded")], form).await
}

async fn mcp_ping(server: &TestServer, token: &str) -> http::Response {
    let bearer = format!("Bearer {token}");
    let headers = [
        ("Content-Type", "application/json"),
        ("Accept", "application/json, text/event-stream"),
        ("MCP-Protocol-Version", "2025-06-18"),
        ("Authorization", bearer.as_str()),
    ];
    http::request(server.addr(), "POST", "/mcp", &headers, &json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }).to_string()).await
}

#[tokio::test]
async fn tokens_and_connected_apps_stop_without_a_recent_sign_in_through_the_provider_and_say_why() {
    const CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";
    // The worked example of RFC 7636, appendix B.
    const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
    const STOPPED: &str = "This Token is stopped, because the Member it acts for last signed in to Turtle with Example ID more than 30 days ago. It works again as soon as they sign in to Turtle with Example ID.";

    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[]).await;
    let admin = server.sign_up().await;
    admin.call("set_allowed_email_domains", json!({ "domains": ["example.org"] })).await;
    let settings = admin.call("set_tokens_need_sign_in", json!({ "days": 30 })).await;
    assert_eq!(settings["tokens_need_sign_in_days"], 30);
    let area = admin.call("create_area", json!({ "name": "Engineering" })).await;
    let area_id = area["id"].as_str().unwrap();
    // The Workspace Admin never signed in through the provider.
    let admins = admin.call("create_token", json!({ "name": "Admin script" })).await["value"].as_str().unwrap().to_string();

    let grace = || Person::verified("subject-grace", "grace@example.org", "Grace Hopper");
    let grace_cookie = session_of(&sign_in_through(&server, &provider, grace(), "/").await);
    let grace_session = server.member_with_cookie(&grace_cookie);
    let grace_id = grace_session.id().await;
    admin.call("set_grant", json!({ "area_id": area_id, "holder": { "kind": "member", "member_id": grace_id }, "role": "read" })).await;
    let token = grace_session.call("create_token", json!({ "name": "Notes" })).await["value"].as_str().unwrap().to_string();
    // An app she connects through OAuth.
    let registered =
        http::request(server.addr(), "POST", "/oauth/register", &[("Content-Type", "application/json")], &json!({ "client_name": "Claude", "redirect_uris": [CALLBACK] }).to_string())
            .await;
    let registered: Value = serde_json::from_str(&registered.body).unwrap();
    let client_id = registered["client_id"].as_str().unwrap();
    let allowed = grace_session
        .call(
            "answer_connection_request",
            json!({ "client_id": client_id, "redirect_uri": CALLBACK, "code_challenge": CHALLENGE, "code_challenge_method": "S256", "allow": true }),
        )
        .await;
    let code = allowed["redirect_to"].as_str().unwrap().split_once("code=").unwrap().1.to_string();
    let form = format!("grant_type=authorization_code&code={code}&client_id={client_id}&redirect_uri={}&code_verifier={VERIFIER}", encode(CALLBACK));
    let issued: Value = serde_json::from_str(&post_form(&server, "/oauth/token", &form).await.body).unwrap();
    let access_token = issued["access_token"].as_str().expect("the app is connected").to_string();
    let refresh_form = format!("grant_type=refresh_token&refresh_token={}&client_id={client_id}", issued["refresh_token"].as_str().unwrap());

    assert_eq!(token_reaches(&server, &token, area_id).await, 200);
    assert_eq!(mcp_ping(&server, &access_token).await.status, 200);

    server.stop().await;
    let_days_pass_since_the_sign_ins(&server, 30);
    server.restart().await;

    // Through the HTTP API and MCP alike, a Token made by hand and the app's.
    for stopped in [&token, &access_token] {
        let bearer = format!("Bearer {stopped}");
        let headers = [("Content-Type", "application/json"), ("Authorization", bearer.as_str())];
        let refused = http::request(server.addr(), "POST", "/api/get_area", &headers, &json!({ "id": area_id }).to_string()).await;
        assert_eq!(refused.status, 401, "{}", refused.body);
        let body: Value = serde_json::from_str(&refused.body).unwrap();
        assert_eq!(body["error"], json!({ "kind": "not_permitted", "message": STOPPED }));

        let refused = mcp_ping(&server, stopped).await;
        assert_eq!(refused.status, 401, "{}", refused.body);
        assert!(refused.header("www-authenticate").unwrap().contains(r#"error="invalid_token""#), "{refused:?}");
        let body: Value = serde_json::from_str(&refused.body).unwrap();
        assert_eq!(body["error"]["message"], STOPPED);
    }
    // The app cannot renew its access, and is told the same.
    let refused = post_form(&server, "/oauth/token", &refresh_form).await;
    assert_eq!(refused.status, 400, "{}", refused.body);
    let body: Value = serde_json::from_str(&refused.body).unwrap();
    assert_eq!(body, json!({ "error": "unauthorized_client", "error_description": STOPPED }));
    // Someone who never signed in through the provider is not concerned.
    assert_eq!(token_reaches(&server, &admins, area_id).await, 200);

    // She and the Workspace Admin see it; her session outlived the restart.
    let grace_session = server.member_with_cookie(&grace_cookie);
    let own = grace_session.call("list_tokens", json!({})).await;
    assert!(own["tokens"].as_array().unwrap().iter().all(|token| token["stopped_since"].is_i64()), "{own}");
    let admin = server.sign_in().await;
    let all = admin.call("list_members_tokens", json!({})).await;
    let stopped: Vec<(&str, bool)> = all["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["token"]["name"].as_str().unwrap(), entry["token"]["stopped_since"].is_i64()))
        .collect();
    assert_eq!(stopped.len(), 3, "{all}");
    assert!(stopped.contains(&("Admin script", false)) && stopped.contains(&("Notes", true)) && stopped.contains(&("Claude", true)), "{all}");

    // Signing in through the provider brings everything back as it was.
    sign_in_through(&server, &provider, grace(), "/").await;
    assert_eq!(token_reaches(&server, &token, area_id).await, 200);
    assert_eq!(mcp_ping(&server, &access_token).await.status, 200);
    let renewed = post_form(&server, "/oauth/token", &refresh_form).await;
    assert_eq!(renewed.status, 200, "the refusal used the refresh token up: {}", renewed.body);

    // Without the provider's settings nothing stops, so the Workspace keeps its Agents.
    server.stop().await;
    let_days_pass_since_the_sign_ins(&server, 30);
    server.restart().await;
    assert_eq!(token_reaches(&server, &token, area_id).await, 401);
    server.forget_env();
    server.restart().await;
    assert_eq!(token_reaches(&server, &token, area_id).await, 200);
    server.stop().await;
    assert!(server.logged().await.iter().any(|line| line.contains("Tokens are set to stop without a recent sign-in")));
}

#[tokio::test]
async fn extra_scopes_are_asked_of_the_provider() {
    let provider = FakeProvider::start().await;
    let mut server = start(&provider.issuer, &[("TURTLE_OIDC_EXTRA_SCOPES", "groups".into())]).await;
    let started = get(server.addr(), "/oidc/start", None).await;
    let address = location(&started);
    let scope = address.split(['?', '&']).find_map(|pair| pair.strip_prefix("scope=")).map(decode);
    assert_eq!(scope.as_deref(), Some("openid email profile groups"));
    server.stop().await;
}

#[test]
fn the_fake_providers_query_values_are_read_back_as_sent() {
    assert_eq!(decode(&encode("/authorize?a=b c")), "/authorize?a=b c");
}
