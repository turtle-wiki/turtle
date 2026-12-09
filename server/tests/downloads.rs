//! Downloads, tested from the outside: an Export made as a download is
//! fetched with `GET /api/downloads/{id}`, once, by whoever made it. What it
//! holds is tested in the core (`ops::export`).
#![cfg(unix)]

mod support;

use serde_json::json;
use support::{http, Member, TestServer};

async fn fetch(server: &TestServer, member: Option<&Member>, url: &str) -> http::Response {
    let cookie = member.map(|member| member.cookie.clone()).unwrap_or_default();
    let headers: Vec<(&str, &str)> = if cookie.is_empty() { vec![] } else { vec![("Cookie", &cookie)] };
    http::request(server.addr(), "GET", url, &headers, "").await
}

#[tokio::test]
async fn an_export_made_as_a_download_is_fetched_once_by_whoever_made_it() {
    let mut server = TestServer::start().await;
    let ada = server.sign_up().await;
    let ken = server.invite(&ada, "Ken").await;
    let area = ada.call("create_area", json!({ "name": "Engineering" })).await["id"].clone();
    ada.call("create_page", json!({ "area_id": area, "title": "Runbook" })).await;

    let exported = ada.call("export", json!({ "area_id": area, "as_download": true })).await;

    assert_eq!(exported["file_name"], "Engineering.zip");
    assert_eq!(exported.get("content"), None);
    let url = exported["download_url"].as_str().unwrap();
    // Refused to anyone else, without using it up.
    assert_eq!(fetch(&server, Some(&ken), url).await.status, 404);
    assert_ne!(fetch(&server, None, url).await.status, 200);

    let fetched = fetch(&server, Some(&ada), url).await;

    assert_eq!(fetched.status, 200, "{}", fetched.body);
    assert_eq!(fetched.header("content-type"), Some("application/zip"));
    assert_eq!(fetched.header("content-disposition"), Some("attachment; filename*=UTF-8''Engineering.zip"));
    assert_eq!(fetched.header("cache-control"), Some("private, no-store"));
    // A ZIP, which names its files as written.
    assert!(fetched.body.starts_with("PK\u{3}\u{4}"));
    assert!(fetched.body.contains("Runbook.md"));
    assert_eq!(fetch(&server, Some(&ada), url).await.status, 404, "fetched a second time");
    server.stop().await;
}

#[tokio::test]
async fn an_export_without_as_download_still_answers_with_the_zip_in_base64() {
    let mut server = TestServer::start().await;
    let ada = server.sign_up().await;
    let area = ada.call("create_area", json!({ "name": "Engineering" })).await["id"].clone();
    ada.call("create_page", json!({ "area_id": area, "title": "Runbook" })).await;

    let exported = ada.call("export", json!({ "area_id": area })).await;

    // "PK\x03\x04", how a ZIP with a file in it starts, in base64.
    assert!(exported["content"].as_str().unwrap().starts_with("UEsDB"), "{exported}");
    assert_eq!(exported.get("download_url"), None);
    server.stop().await;
}

#[tokio::test]
async fn a_read_only_token_exports_as_a_download_and_fetches_it() {
    let mut server = TestServer::start().await;
    let ada = server.sign_up().await;
    let area = ada.call("create_area", json!({ "name": "Engineering" })).await["id"].clone();
    ada.call("create_page", json!({ "area_id": area, "title": "Runbook" })).await;
    let token = ada.call("create_token", json!({ "name": "Reader", "read_only": true })).await["value"]
        .as_str()
        .unwrap()
        .to_string();
    let bearer = format!("Bearer {token}");
    let input = json!({ "area_id": area, "as_download": true }).to_string();
    let exported = http::request(
        server.addr(),
        "POST",
        "/api/export",
        &[("Content-Type", "application/json"), ("Authorization", &bearer)],
        &input,
    )
    .await;
    assert_eq!(exported.status, 200, "{}", exported.body);
    let exported: serde_json::Value = serde_json::from_str(&exported.body).unwrap();
    let url = exported["download_url"].as_str().unwrap();

    // Exporting changes nothing, so a read-only Token may, and fetch it too.
    let fetched = http::request(server.addr(), "GET", url, &[("Authorization", &bearer)], "").await;

    assert_eq!(fetched.status, 200, "{}", fetched.body);
    assert!(fetched.body.starts_with("PK\u{3}\u{4}"));
    server.stop().await;
}
