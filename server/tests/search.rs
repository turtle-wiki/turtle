//! Search against the real server: what is written becomes findable, and its
//! Page links show as Backlinks, within a
//! few seconds, and a missing index is rebuilt on start.
#![cfg(unix)]

mod support;

use serde_json::json;
use std::time::{Duration, Instant};
use support::{http, Member, TestServer};

/// What "within a few seconds" means here.
const FINDABLE_WITHIN: Duration = Duration::from_secs(5);

/// Searches until `query` finds the Page, and says how long that took.
async fn wait_until_found(member: &Member, query: &str, page: &str) -> Duration {
    let started = Instant::now();
    loop {
        let found = member.call("search", json!({ "query": query })).await;
        let ids: Vec<&str> = found["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|result| result["page_id"].as_str().unwrap())
            .collect();
        if ids == [page] {
            return started.elapsed();
        }
        assert!(started.elapsed() < FINDABLE_WITHIN, "{query} did not find {page} in time: {found}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn an_edit_in_the_editor_is_findable_within_a_few_seconds() {
    let mut server = TestServer::start().await;
    let member = server.sign_up().await;
    let page = member.create_page("Roadmap").await;
    wait_until_found(&member, "roadmap", &page).await;
    let editor = server.connect(&member, &page).await;

    editor.append_paragraph("The Kubernetes rollout starts in March.");

    wait_until_found(&member, "kubernetes", &page).await;
    server.stop().await;
}

#[tokio::test]
async fn a_missing_index_is_rebuilt_on_start() {
    let mut server = TestServer::start().await;
    let member = server.sign_up().await;
    let page = member.create_page("Roadmap").await;
    let signed_in = [("Cookie", member.cookie.as_str())];
    let markdown = format!("/api/pages/{page}/markdown");
    let written = http::request(server.addr(), "PUT", &markdown, &signed_in, "Hire two engineers.\n").await;
    assert_eq!(written.status, 204);
    wait_until_found(&member, "engineers", &page).await;
    server.stop().await;

    std::fs::remove_dir_all(server.data_dir().join("search")).unwrap();
    server.restart().await;

    let member = server.sign_in().await;
    wait_until_found(&member, "engineers", &page).await;
    server.stop().await;
}

/// Asks for the Backlinks of `page` until they are `expected`.
async fn wait_for_backlinks(member: &Member, page: &str, expected: &[&str]) {
    let started = Instant::now();
    loop {
        let listed = member.call("list_backlinks", json!({ "page_id": page })).await;
        let ids: Vec<&str> = listed["pages"].as_array().unwrap().iter().map(|page| page["id"].as_str().unwrap()).collect();
        if ids == expected {
            return;
        }
        assert!(started.elapsed() < FINDABLE_WITHIN, "the Backlinks of {page} are not {expected:?} in time: {listed}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn a_page_link_written_or_removed_shows_in_the_backlinks_within_a_few_seconds() {
    let mut server = TestServer::start().await;
    let member = server.sign_up().await;
    let setup = member.create_page("Setup").await;
    let handbook = member.create_page("Handbook").await;
    let signed_in = [("Cookie", member.cookie.as_str())];
    let markdown = format!("/api/pages/{handbook}/markdown");

    let linked = format!("Read [Setup](turtle:{setup}) first.\n");
    assert_eq!(http::request(server.addr(), "PUT", &markdown, &signed_in, &linked).await.status, 204);
    wait_for_backlinks(&member, &setup, &[&handbook]).await;

    assert_eq!(http::request(server.addr(), "PUT", &markdown, &signed_in, "Nothing to read.\n").await.status, 204);
    wait_for_backlinks(&member, &setup, &[]).await;
    server.stop().await;
}
