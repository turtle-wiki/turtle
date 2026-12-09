//! `turtle backup <directory>`, against the real server: a backup written
//! while Turtle runs, or while it is stopped, is a data directory, and a
//! Turtle started on a copy of it serves what the first one held.
#![cfg(unix)]

mod support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::Output;
use support::{http, Member, TestServer};

/// A PNG of one pixel.
const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

/// Runs `turtle backup <target>` on the Turtle in `data_dir`.
async fn turtle_backup(data_dir: &Path, target: &Path) -> Output {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_turtle"));
    command.arg("backup").arg(target);
    for name in ["TURTLE_HOST", "TURTLE_PORT", "PORT", "TURTLE_PUBLIC", "TURTLE_PUBLIC_URL"] {
        command.env_remove(name);
    }
    command.env("TURTLE_DATA", data_dir);
    tokio::time::timeout(std::time::Duration::from_secs(30), command.output())
        .await
        .expect("turtle backup did not finish within the timeout")
        .expect("running turtle backup")
}

/// What the command printed, and what it complained of.
fn said(output: &Output) -> (String, String) {
    (String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned())
}

/// The names of what lies in a directory, in order.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// What a Turtle holds that a backup must bring back, as its Workspace
/// Admin sees it.
#[derive(Debug, PartialEq)]
struct Held {
    tree: Value,
    markdown: Value,
    versions: Value,
    first_version: Value,
    members: Value,
    tokens: Value,
    attachments: Value,
    attachment: Value,
    picture: String,
}

async fn held(server: &TestServer, admin: &Member, area: &str, page: &str, attachment: &str) -> Held {
    let members = admin.call("list_members", json!({})).await;
    let picture = members["members"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|member| member["picture"].as_str())
        .expect("a Member with a picture")
        .to_string();
    let picture = http::request(server.addr(), "GET", &picture, &[("Cookie", &admin.cookie)], "").await;
    assert_eq!(picture.status, 200, "the picture: {}", picture.body);
    Held {
        tree: admin.call("get_tree", json!({ "area_id": area })).await,
        markdown: admin.call("get_page_markdown", json!({ "page_id": page })).await,
        versions: admin.call("list_versions", json!({ "page_id": page })).await,
        first_version: admin.call("get_version", json!({ "page_id": page, "number": 1 })).await,
        members,
        tokens: admin.call("list_tokens", json!({})).await,
        attachments: admin.call("list_attachments", json!({ "id": page })).await,
        attachment: admin.call("read_attachment", json!({ "id": attachment })).await,
        picture: picture.body,
    }
}

/// A Turtle with a Workspace Admin and a Member, a Page with two Versions
/// and an Attachment, a Profile picture and a Token.
struct Filled {
    server: TestServer,
    area: String,
    page: String,
    attachment: String,
    token: String,
}

async fn filled() -> Filled {
    let server = TestServer::start_reporting_saves().await;
    let ada = server.sign_up().await;
    let grace = server.invite(&ada, "Grace").await;
    grace.call("set_profile_picture", json!({ "content": PNG_BASE64 })).await;
    let area = ada.call("create_area", json!({ "name": "Engineering" })).await["id"].as_str().unwrap().to_string();
    let page = ada.call("create_page", json!({ "area_id": area, "title": "Runbook", "markdown": "Restart the service.\n" })).await;
    let page = page["id"].as_str().unwrap().to_string();
    server.take_saves().await;
    ada.call("replace_page", json!({ "page_id": page, "markdown": "Restart the service, then check the gauge.\n" })).await;
    // Turtle writes changed Pages to the database every two seconds, and a
    // backup holds what is in the database.
    server.next_save("the Page's content is in the database").await;
    let attached = ada.call("attach_file", json!({ "page_id": page, "name": "deploy notes.txt", "content": "aGVsbG8=" })).await;
    let attachment = attached["id"].as_str().unwrap().to_string();
    let token = ada.call("create_token", json!({ "name": "Claude" })).await["value"].as_str().unwrap().to_string();
    Filled { server, area, page, attachment, token }
}

/// Asks the Turtle restored from `backup` for everything `filled` holds,
/// and for what only a Turtle that works can answer.
async fn restored_holds(backup: &Path, filled: &Filled, before: &Held) {
    let mut restored = TestServer::start_on_copy_of(backup).await;
    // The password is the one the first Turtle knew.
    let ada = restored.sign_in().await;
    assert_eq!(&held(&restored, &ada, &filled.area, &filled.page, &filled.attachment).await, before);
    assert_eq!(before.markdown["markdown"], "Restart the service, then check the gauge.\n");
    assert_eq!(before.versions["versions"].as_array().unwrap().len(), 2);
    assert_eq!(before.attachment["content"], "aGVsbG8=");

    let bearer = format!("Bearer {}", filled.token);
    let through_token = http::request(
        restored.addr(),
        "POST",
        "/api/get_page_markdown",
        &[("Content-Type", "application/json"), ("Authorization", &bearer)],
        &json!({ "page_id": filled.page }).to_string(),
    )
    .await;
    assert_eq!(through_token.status, 200, "the Token still works: {}", through_token.body);

    // The search index is not in a backup: Turtle builds it from the database.
    let found = ada.call("search", json!({ "query": "gauge" })).await;
    assert_eq!(found["results"][0]["page_id"], filled.page.as_str(), "{found}");
    restored.stop().await;
}

#[tokio::test]
async fn a_backup_of_a_running_turtle_restores_what_it_held() {
    let mut filled = filled().await;
    let ada = filled.server.sign_in().await;
    let before = held(&filled.server, &ada, &filled.area, &filled.page, &filled.attachment).await;
    let parent = tempfile::tempdir().unwrap();
    let backup = parent.path().join("backups/2026-12-09");

    let output = turtle_backup(filled.server.data_dir(), &backup).await;

    let (printed, complained) = said(&output);
    assert!(output.status.success(), "{printed}{complained}");
    assert_eq!(printed.lines().count(), 1, "one line: {printed}");
    assert!(printed.contains(backup.to_str().unwrap()), "{printed}");
    assert_eq!(complained, "");
    assert_eq!(entries(&backup), ["attachments", "profile-pictures", "turtle.db"], "a data directory without the search index");
    // The Turtle that was backed up goes on as before.
    assert_eq!(held(&filled.server, &ada, &filled.area, &filled.page, &filled.attachment).await, before);

    restored_holds(&backup, &filled, &before).await;
    filled.server.stop().await;
}

#[tokio::test]
async fn a_backup_of_a_stopped_turtle_restores_what_it_held() {
    let mut filled = filled().await;
    let ada = filled.server.sign_in().await;
    let before = held(&filled.server, &ada, &filled.area, &filled.page, &filled.attachment).await;
    filled.server.stop().await;
    let backup = tempfile::tempdir().unwrap();

    let output = turtle_backup(filled.server.data_dir(), backup.path()).await;

    let (printed, complained) = said(&output);
    assert!(output.status.success(), "an empty directory is taken: {printed}{complained}");
    restored_holds(backup.path(), &filled, &before).await;
}

#[tokio::test]
async fn a_directory_that_holds_files_is_refused_and_left_as_it_is() {
    let mut server = TestServer::start().await;
    server.sign_up().await;
    let target = tempfile::tempdir().unwrap();
    std::fs::write(target.path().join("notes.txt"), "mine").unwrap();

    let output = turtle_backup(server.data_dir(), target.path()).await;

    let (printed, complained) = said(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}{complained}");
    assert_eq!(printed, "");
    assert!(complained.contains("holds files") && complained.contains("does not exist yet or is empty"), "{complained}");
    assert_eq!(entries(target.path()), ["notes.txt"]);
    assert_eq!(std::fs::read_to_string(target.path().join("notes.txt")).unwrap(), "mine");
    server.stop().await;
}

#[tokio::test]
async fn a_data_directory_without_a_turtle_is_refused_and_nothing_is_written() {
    let parent = tempfile::tempdir().unwrap();
    let no_turtle = parent.path().join("no-turtle");
    let target = parent.path().join("backup");

    let output = turtle_backup(&no_turtle, &target).await;

    let (printed, complained) = said(&output);
    assert_eq!(output.status.code(), Some(1), "{printed}{complained}");
    assert!(complained.contains("There is no Turtle in") && complained.contains("TURTLE_DATA"), "{complained}");
    assert!(!target.exists(), "no backup of nothing");
    assert!(!no_turtle.exists(), "and no new Turtle");
}

#[tokio::test]
async fn the_command_says_how_it_is_used() {
    let parent = tempfile::tempdir().unwrap();
    for args in [vec![], vec!["one", "two"]] {
        let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_turtle"));
        command.arg("backup").args(&args).env("TURTLE_DATA", parent.path().join("data"));
        let output = command.output().await.unwrap();
        let (_, complained) = said(&output);
        assert_eq!(output.status.code(), Some(1));
        assert!(complained.contains("Use: turtle backup <directory>"), "{complained}");
    }
    assert_eq!(entries(parent.path()), Vec::<String>::new());
}
