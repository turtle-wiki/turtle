//! The health check monitoring calls (`GET /healthz`), and `turtle health`,
//! which the container image's `HEALTHCHECK` runs.

mod support;

use serde_json::{json, Value};
use std::path::Path;
use std::process::Output;
use support::{http, DemoEnv, TestServer};

const HEALTHY: &str = r#"{"status":"ok","checks":{"database":"ok","data_directory":"ok"}}"#;

async fn health(server: &TestServer) -> http::Response {
    http::request(server.addr(), "GET", "/healthz", &[], "").await
}

fn body(response: &http::Response) -> Value {
    serde_json::from_str(&response.body).unwrap_or_else(|_| panic!("the health check answers with JSON: {}", response.body))
}

#[tokio::test]
async fn a_healthy_turtle_says_so_to_anyone() {
    let demo = DemoEnv { email: Some("grace@example.org".into()), password: Some("try turtle now".into()), reset_hours: None };
    for server in [TestServer::start().await, TestServer::start_public(None).await, TestServer::start_as_demo(demo).await] {
        let response = health(&server).await;
        assert_eq!((response.status, response.body.as_str()), (200, HEALTHY));
        assert_eq!(response.header("content-type"), Some("application/json"));
        assert_eq!(response.header("cache-control"), Some("no-store"));
    }
}

#[tokio::test]
async fn a_database_that_cannot_be_read_fails_the_check_and_only_that() {
    let server = TestServer::start().await;
    let database = server.data_dir().join("turtle.db");
    let away = server.data_dir().join("turtle.db.away");
    std::fs::rename(&database, &away).unwrap();

    let response = health(&server).await;
    assert_eq!(response.status, 503);
    assert_eq!(body(&response), json!({"status": "fail", "checks": {"database": "fail", "data_directory": "ok"}}));

    std::fs::rename(&away, &database).unwrap();
    assert_eq!(health(&server).await.status, 200, "the check is made anew on every call");
}

#[tokio::test]
async fn a_data_directory_that_cannot_be_written_fails_the_check() {
    use std::os::unix::fs::PermissionsExt;
    let server = TestServer::start().await;
    let data_dir = server.data_dir();
    std::fs::set_permissions(data_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Permissions do not hold back root, as in some containers.
    if std::fs::File::create(data_dir.join("probe")).is_ok() {
        std::fs::remove_file(data_dir.join("probe")).unwrap();
        std::fs::set_permissions(data_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("skipped: permissions do not keep this user from writing");
        return;
    }

    let response = health(&server).await;
    std::fs::set_permissions(data_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(response.status, 503);
    assert_eq!(body(&response), json!({"status": "fail", "checks": {"database": "ok", "data_directory": "fail"}}));
}

#[tokio::test]
async fn a_missing_data_directory_fails_both_checks_and_says_nothing_more() {
    let server = TestServer::start().await;
    let data_dir = server.data_dir().to_path_buf();
    let away = data_dir.with_extension("away");
    std::fs::rename(&data_dir, &away).unwrap();

    let response = health(&server).await;
    std::fs::rename(&away, &data_dir).unwrap();
    assert_eq!(response.status, 503);
    assert_eq!(response.body, r#"{"status":"fail","checks":{"database":"fail","data_directory":"fail"}}"#);
}

#[tokio::test]
async fn checking_leaves_nothing_behind_in_the_data_directory() {
    let server = TestServer::start().await;
    let before = entries(server.data_dir());
    for _ in 0..5 {
        assert_eq!(health(&server).await.status, 200);
    }
    assert_eq!(entries(server.data_dir()), before);
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[tokio::test]
async fn a_public_turtle_keeps_crawlers_off_the_health_check() {
    let server = TestServer::start_public(Some("https://docs.example.org")).await;
    let robots = http::request(server.addr(), "GET", "/robots.txt", &[], "").await.body;
    assert!(robots.lines().any(|line| line == "Disallow: /healthz"), "{robots}");
}

/// Runs `turtle health` with these settings, and nothing else of Turtle's.
async fn turtle_health(env: &[(&str, &str)]) -> Output {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_turtle"));
    command.arg("health");
    for name in ["TURTLE_HOST", "TURTLE_PORT", "PORT", "TURTLE_DATA", "TURTLE_PUBLIC"] {
        command.env_remove(name);
    }
    command.envs(env.iter().copied());
    tokio::time::timeout(std::time::Duration::from_secs(20), command.output())
        .await
        .expect("turtle health did not finish within the timeout")
        .expect("running turtle health")
}

#[tokio::test]
async fn turtle_health_succeeds_against_a_healthy_turtle_listening_on_every_address() {
    let server = TestServer::start_listening_on("0.0.0.0").await;
    let port = server.addr().port().to_string();
    let untouched = tempfile::tempdir().unwrap().path().join("not-created");
    let output = turtle_health(&[("TURTLE_HOST", "0.0.0.0"), ("TURTLE_PORT", &port), ("TURTLE_DATA", untouched.to_str().unwrap())]).await;
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(said.lines().count(), 1, "one line: {said}");
    assert!(!said.contains("Starting Turtle"), "{said}");
    assert!(!untouched.exists(), "turtle health opens no data directory");
}

#[tokio::test]
async fn turtle_health_fails_when_a_check_fails() {
    let server = TestServer::start().await;
    let database = server.data_dir().join("turtle.db");
    let away = server.data_dir().join("turtle.db.away");
    std::fs::rename(&database, &away).unwrap();

    let port = server.addr().port().to_string();
    let output = turtle_health(&[("TURTLE_PORT", &port)]).await;
    std::fs::rename(&away, &database).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("database"), "{said}");
}

#[tokio::test]
async fn turtle_health_fails_when_nothing_listens() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let output = turtle_health(&[("PORT", &port)]).await;
    assert_eq!(output.status.code(), Some(1));
}
