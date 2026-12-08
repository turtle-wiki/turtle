//! The headers every response carries, so a browser sniffs no type, sends
//! no address of Turtle's to other sites and shows Turtle in no frame of
//! another page (ASVS 14.4.4, 14.4.6 and 14.4.7).

mod support;

use serde_json::json;
use support::{http, TestServer};

fn assert_hardened(response: &http::Response, what: &str) {
    assert_eq!(response.header("X-Content-Type-Options"), Some("nosniff"), "{what}: {response:?}");
    assert_eq!(response.header("Referrer-Policy"), Some("same-origin"), "{what}: {response:?}");
    assert_eq!(response.header("X-Frame-Options"), Some("DENY"), "{what}: {response:?}");
    assert_eq!(response.header("Content-Security-Policy"), Some("frame-ancestors 'none'"), "{what}: {response:?}");
}

#[tokio::test]
async fn the_web_app_and_the_api_are_not_sniffed_referred_or_framed() {
    let server = TestServer::start().await;

    // Whether or not the web app was built into this binary.
    let shell = http::request(server.addr(), "GET", "/", &[], "").await;
    assert_hardened(&shell, "the web app");

    let screen = http::request(server.addr(), "GET", "/reset-password/0123", &[], "").await;
    assert_hardened(&screen, "a screen of the web app");

    let operation = http::request(server.addr(), "POST", "/api/get_session", &[("Content-Type", "application/json")], "{}").await;
    assert_eq!(operation.status, 200);
    assert_hardened(&operation, "an operation");

    let refused = http::request(server.addr(), "POST", "/api/list_areas", &[("Content-Type", "application/json")], "{}").await;
    assert_hardened(&refused, "a refused operation");

    let picture = http::request(server.addr(), "GET", "/api/profile_pictures/0123", &[], "").await;
    assert_hardened(&picture, "an image route");

    let published = http::request(server.addr(), "GET", "/p/0123", &[], "").await;
    assert_hardened(&published, "a public Turtle's page");
}

#[tokio::test]
async fn a_route_with_a_policy_of_its_own_keeps_it() {
    let server = TestServer::start().await;
    let ada = server.sign_up().await;
    let areas = ada.call("list_areas", json!({})).await;
    let personal = areas["areas"][0]["id"].as_str().unwrap().to_string();
    let page = ada.call("create_page", json!({"area_id": personal, "title": "Notes"})).await;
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
}
