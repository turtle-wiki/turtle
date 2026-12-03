//! Refusals in a person's language, against the real server: the web app
//! gets them in the language chosen on the account, else the one the
//! browser asks for; a Token and MCP always get English.
#![cfg(unix)]

mod support;

use serde_json::{json, Value};
use support::{http, Member, TestServer};

/// Calls an operation as the web app does, with the cookie if signed in and
/// the language it shows in `Accept-Language`; the status and the refusal.
async fn refused(server: &TestServer, member: Option<&Member>, accept_language: Option<&str>, operation: &str, input: Value) -> (u16, Value) {
    let mut headers = vec![("Content-Type", "application/json")];
    if let Some(member) = member {
        headers.push(("Cookie", &member.cookie));
    }
    if let Some(language) = accept_language {
        headers.push(("Accept-Language", language));
    }
    let response = http::request(server.addr(), "POST", &format!("/api/{operation}"), &headers, &input.to_string()).await;
    let body: Value = serde_json::from_str(&response.body).expect("a refusal is JSON");
    (response.status, body["error"].clone())
}

#[tokio::test]
async fn a_german_speaking_member_is_refused_in_german_through_the_web_app_and_in_english_with_a_token() {
    let server = TestServer::start().await;
    let ada = server.sign_up().await;
    ada.call("set_language", json!({ "language": "de" })).await;

    // The account's choice wins over what the browser asks for.
    let (status, error) = refused(&server, Some(&ada), Some("en-GB,en"), "create_area", json!({ "name": " " })).await;
    assert_eq!(status, 400);
    assert_eq!(error, json!({ "kind": "invalid_input", "message": "Einen Namen für den Bereich eingeben." }));

    let created = ada.call("create_token", json!({ "name": "Script" })).await;
    let bearer = format!("Bearer {}", created["value"].as_str().unwrap());
    let headers = [("Content-Type", "application/json"), ("Authorization", bearer.as_str()), ("Accept-Language", "de")];
    let through_token = http::request(server.addr(), "POST", "/api/create_area", &headers, &json!({ "name": " " }).to_string()).await;
    let body: Value = serde_json::from_str(&through_token.body).unwrap();
    assert_eq!(body["error"]["message"], "Enter a name for the Area.");

    let message = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "create_area", "arguments": { "name": " " } },
    });
    let mcp_headers = [
        ("Content-Type", "application/json"),
        ("Accept", "application/json, text/event-stream"),
        ("MCP-Protocol-Version", "2025-06-18"),
        ("Authorization", bearer.as_str()),
        ("Accept-Language", "de"),
    ];
    let through_mcp = http::request(server.addr(), "POST", "/mcp", &mcp_headers, &message.to_string()).await;
    let answer: Value = serde_json::from_str(&through_mcp.body).unwrap();
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    assert_eq!(answer["result"]["content"][0]["text"], "Enter a name for the Area.");
}

#[tokio::test]
async fn someone_signed_out_or_following_the_browser_is_refused_in_the_language_the_browser_asks_for() {
    let server = TestServer::start().await;
    let ada = server.sign_up().await;
    let wrong = json!({ "email": "ada@example.org", "password": "wrong horse battery" });

    let (_, german) = refused(&server, None, Some("de-DE,de;q=0.9,en;q=0.8"), "sign_in", wrong.clone()).await;
    assert_eq!(german["message"], "Diese E-Mail-Adresse und dieses Passwort passen zu keinem Konto.");
    let (_, english) = refused(&server, None, None, "sign_in", wrong.clone()).await;
    assert_eq!(english["message"], "That email address and password do not match an account.");
    let (_, unknown) = refused(&server, None, Some("fr"), "sign_in", wrong).await;
    assert_eq!(unknown["message"], "That email address and password do not match an account.");

    let area = ada.call("create_area", json!({ "name": "Engineering" })).await;
    let (_, following) = refused(&server, Some(&ada), Some("de"), "create_page", json!({ "area_id": area["id"], "title": "" })).await;
    assert_eq!(following, json!({ "kind": "invalid_input", "message": "Einen Titel eingeben." }));
}
