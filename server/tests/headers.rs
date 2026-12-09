//! The headers every response carries, so a browser sniffs no type, sends
//! no address of Turtle's to other sites, shows Turtle in no frame of
//! another page and runs no script but Turtle's own (ASVS 14.4.3, 14.4.4,
//! 14.4.6 and 14.4.7).

mod support;

use serde_json::json;
use support::{http, TestServer};

/// The policy of everything that sets none of its own: scripts from Turtle
/// alone, no plugin, no `<base>`, no frame.
const POLICY: &str = "script-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

/// The share reader's own policy, which loads nothing from outside at all.
const SHARE_READER_POLICY: &str = "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; script-src 'self'; connect-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

fn assert_hardened(response: &http::Response, what: &str) {
    assert_eq!(response.header("X-Content-Type-Options"), Some("nosniff"), "{what}: {response:?}");
    assert_eq!(response.header("Referrer-Policy"), Some("same-origin"), "{what}: {response:?}");
    assert_eq!(response.header("X-Frame-Options"), Some("DENY"), "{what}: {response:?}");
    assert_eq!(response.header("Content-Security-Policy"), Some(POLICY), "{what}: {response:?}");
}

/// Every `<script …>` tag in a page, as written.
fn script_tags(html: &str) -> Vec<&str> {
    html.match_indices("<script")
        .map(|(at, _)| &html[at..at + html[at..].find('>').map_or(html.len() - at, |end| end + 1)])
        .collect()
}

/// The policy allows no inline script, so a page that held one would lose it.
fn assert_no_inline_script(response: &http::Response, what: &str) {
    for tag in script_tags(&response.body) {
        assert!(tag.contains(" src=\""), "{what} holds an inline script the policy refuses: {tag}");
    }
}

async fn get(server: &TestServer, path: &str) -> http::Response {
    http::request(server.addr(), "GET", path, &[], "").await
}

#[tokio::test]
async fn the_web_app_and_the_api_are_not_sniffed_referred_or_framed_and_run_only_turtles_scripts() {
    let server = TestServer::start().await;

    // Whether or not the web app was built into this binary.
    let shell = get(&server, "/").await;
    assert_hardened(&shell, "the web app");
    assert_no_inline_script(&shell, "the web app");

    let screen = get(&server, "/reset-password/0123").await;
    assert_hardened(&screen, "a screen of the web app");

    let operation = http::request(server.addr(), "POST", "/api/get_session", &[("Content-Type", "application/json")], "{}").await;
    assert_eq!(operation.status, 200);
    assert_hardened(&operation, "an operation");

    let refused = http::request(server.addr(), "POST", "/api/list_areas", &[("Content-Type", "application/json")], "{}").await;
    assert_hardened(&refused, "a refused operation");

    let picture = get(&server, "/api/profile_pictures/0123").await;
    assert_hardened(&picture, "an image route");

    // Not a Public Turtle: the web app as it is.
    let page = get(&server, "/p/0123").await;
    assert_hardened(&page, "a Page's address");
    let area = get(&server, "/a/0123/handbook").await;
    assert_hardened(&area, "an Area's address");
}

#[tokio::test]
async fn a_file_of_the_web_app_the_browser_holds_is_checked_and_not_sent_again() {
    let server = TestServer::start().await;
    let shell = get(&server, "/").await;
    if shell.status == 404 {
        // CI tests a server built without the web app, which holds no file
        // to check; the web app module's own tests cover it there.
        assert!(shell.body.contains("built without the web app"), "{shell:?}");
        eprintln!("skipped: this Turtle was built without the web app");
        return;
    }

    let mut tags = Vec::new();
    // appearance.js and the web app stand before the first paint; a Page's
    // address is answered with the web app.
    for path in ["/appearance.js", "/", "/p/0123"] {
        let first = get(&server, path).await;
        assert_eq!(first.status, 200, "{path}: {first:?}");
        assert_eq!(first.header("Cache-Control"), Some("no-cache"), "{path}: {first:?}");
        let etag = first.header("ETag").unwrap_or_else(|| panic!("{path} has no ETag: {first:?}")).to_string();

        let held = http::request(server.addr(), "GET", path, &[("If-None-Match", &etag)], "").await;
        assert_eq!(held.status, 304, "{path}: {held:?}");
        assert_eq!(held.body, "", "{path}: {held:?}");
        assert_eq!(held.header("ETag"), Some(etag.as_str()), "{path}: {held:?}");
        assert_eq!(held.header("Cache-Control"), Some("no-cache"), "{path}: {held:?}");
        assert_hardened(&held, path);

        let earlier = "\"from-an-earlier-release\"";
        let replaced = http::request(server.addr(), "GET", path, &[("If-None-Match", earlier)], "").await;
        assert_eq!(replaced.status, 200, "{path}: {replaced:?}");
        assert_eq!(replaced.body, first.body, "{path}");
        assert_eq!(replaced.header("ETag"), Some(etag.as_str()), "{path}: {replaced:?}");
        assert_hardened(&replaced, path);
        tags.push(etag);
    }
    assert_ne!(tags[0], tags[1], "appearance.js and the web app are different files");
    assert_eq!(tags[1], tags[2], "a Page's address is answered with the web app");
}

#[tokio::test]
async fn a_public_turtles_pages_run_only_turtles_scripts() {
    let server = TestServer::start_public(Some("https://docs.example.org")).await;
    let ada = server.sign_up().await;
    let handbook = ada.call("create_area", json!({"name": "Handbook"})).await["id"].as_str().unwrap().to_string();
    let markdown = "Install Turtle in five minutes.\n\n<script>alert(1)</script>\n";
    let install = ada.call("create_page", json!({"area_id": handbook, "title": "Install", "markdown": markdown})).await;
    let install = install["id"].as_str().unwrap().to_string();

    // Read by nobody signed in, with the content written into the page.
    for path in [format!("/p/{install}"), format!("/p/{install}/install")] {
        let page = get(&server, &path).await;
        assert_eq!(page.status, 200, "{path}");
        assert!(page.body.contains("<p>Install Turtle in five minutes.</p>"), "{path}: {}", page.body);
        assert_hardened(&page, &path);
        assert_no_inline_script(&page, &path);
    }
    for path in [format!("/a/{handbook}"), format!("/a/{handbook}/handbook")] {
        let area = get(&server, &path).await;
        assert_eq!(area.status, 200, "{path}");
        assert!(area.body.contains("<h1>Handbook</h1>"), "{path}: {}", area.body);
        assert_hardened(&area, &path);
        assert_no_inline_script(&area, &path);
    }
    // One that anyone may not read is answered with the web app as it is.
    let hidden = get(&server, "/p/0123").await;
    assert_hardened(&hidden, "a Page that is not there");
}

#[tokio::test]
async fn the_consent_screen_runs_only_turtles_scripts() {
    let server = TestServer::start_with_public_url("https://turtle.example.org").await;
    let callback = "https://claude.ai/api/mcp/auth_callback";
    let registration = json!({
        "client_name": "Claude",
        "redirect_uris": [callback],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let registered =
        http::request(server.addr(), "POST", "/oauth/register", &[("Content-Type", "application/json")], &registration.to_string()).await;
    assert_eq!(registered.status, 201, "{}", registered.body);
    let registered: serde_json::Value = serde_json::from_str(&registered.body).unwrap();
    let client_id = registered["client_id"].as_str().unwrap();

    // The browser goes to the authorization endpoint and on to the consent screen.
    let query = format!(
        "response_type=code&client_id={client_id}&redirect_uri=https%3A%2F%2Fclaude.ai%2Fapi%2Fmcp%2Fauth_callback&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256&state=xyz"
    );
    let authorize = get(&server, &format!("/oauth/authorize?{query}")).await;
    assert!((300..400).contains(&authorize.status), "{}: {}", authorize.status, authorize.body);
    assert_hardened(&authorize, "the authorization endpoint");
    let consent = authorize.header("location").unwrap().to_string();
    assert!(consent.starts_with("/authorize?"), "{consent}");

    let screen = get(&server, &consent).await;
    assert_hardened(&screen, "the consent screen");
    // It may send its answer on to the app's own address, which a
    // `form-action` would refuse.
    assert!(!screen.header("Content-Security-Policy").unwrap().contains("form-action"), "{screen:?}");
}

#[tokio::test]
async fn a_route_with_a_policy_of_its_own_keeps_it() {
    let server = TestServer::start().await;
    let ada = server.sign_up().await;
    let handbook = ada.call("create_area", json!({"name": "Handbook"})).await["id"].as_str().unwrap().to_string();
    let page = ada.call("create_page", json!({"area_id": handbook, "title": "Notes"})).await;
    let page = page["id"].as_str().unwrap().to_string();
    // "hello" in base64.
    let attached = ada.call("attach_file", json!({"page_id": page, "name": "notes.txt", "content": "aGVsbG8="})).await;
    let attachment = attached["id"].as_str().unwrap();

    let path = format!("/api/attachments/{attachment}");
    let file = http::request(server.addr(), "GET", &path, &[("Cookie", &ada.cookie)], "").await;
    assert_eq!(file.status, 200);
    assert_eq!(file.header("Content-Security-Policy"), Some("sandbox; frame-ancestors 'none'"), "{file:?}");
    assert_eq!(file.header("X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(file.header("X-Frame-Options"), Some("DENY"));

    // The share reader: a Page, and the Attachment as it serves it.
    let link = ada.call("create_share_link", json!({"area_id": handbook, "entry_id": page})).await;
    let address = link["address"].as_str().unwrap();
    let link = address.strip_prefix(address.split("/s/").next().unwrap()).unwrap();
    let shared = get(&server, link).await;
    assert_eq!(shared.status, 200, "{shared:?}");
    assert_eq!(shared.header("Content-Security-Policy"), Some(SHARE_READER_POLICY), "{shared:?}");
    assert_no_inline_script(&shared, "the share reader");
    let shared_file = get(&server, &format!("{link}/attachments/{attachment}")).await;
    assert_eq!(shared_file.status, 200, "{shared_file:?}");
    assert_eq!(shared_file.header("Content-Security-Policy"), Some("sandbox; frame-ancestors 'none'"), "{shared_file:?}");
}
