//! The health check for monitoring: `GET /healthz`, answered without
//! signing in, and `turtle health`, which asks a running Turtle for it.

mod support;

use std::net::{Ipv4Addr, TcpListener};
use std::process::Output;
use support::http::{self, Response};
use support::{DemoEnv, TestServer};

const HEALTHY: &str = r#"{"status":"ok","checks":{"database":"ok","data_directory":"ok"}}"#;

async fn healthz(server: &TestServer) -> Response {
    http::request(server.addr(), "GET", "/healthz", &[], "").await
}

/// Runs `turtle health` with only these settings, on a data directory that
/// does not exist, so the test sees whether it opens one.
async fn turtle_health(settings: &[(&str, &str)]) -> (Output, bool) {
    let nowhere = tempfile::tempdir().unwrap();
    let data_dir = nowhere.path().join("turtle-data");
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_turtle"));
    command
        .arg("health")
        .env_remove("TURTLE_HOST")
        .env_remove("TURTLE_PORT")
        .env_remove("PORT")
        .env("TURTLE_DATA", &data_dir)
        .kill_on_drop(true);
    for (name, value) in settings {
        command.env(name, value);
    }
    let output = tokio::time::timeout(std::time::Duration::from_secs(20), command.output())
        .await
        .expect("turtle health finished in time")
        .expect("running turtle health");
    (output, data_dir.exists())
}

fn printed(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[tokio::test]
async fn a_healthy_turtle_says_so_to_anyone_without_signing_in() {
    let server = TestServer::start().await;
    let answer = healthz(&server).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.body, HEALTHY);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    assert_eq!(answer.header("cache-control"), Some("no-store"));
}

#[tokio::test]
async fn a_public_turtle_and_a_demo_answer_the_health_check_too() {
    let public = TestServer::start_public(Some("https://docs.example.org")).await;
    let answer = healthz(&public).await;
    assert_eq!((answer.status, answer.body.as_str()), (200, HEALTHY));

    let demo = DemoEnv { email: Some("grace@example.org".into()), password: Some("try turtle now".into()), reset_hours: None };
    let demo = TestServer::start_as_demo(demo).await;
    let answer = healthz(&demo).await;
    assert_eq!((answer.status, answer.body.as_str()), (200, HEALTHY));
}

#[tokio::test]
async fn without_its_database_turtle_answers_503_naming_only_the_database() {
    let server = TestServer::start().await;
    server.sign_up().await;
    std::fs::remove_file(server.data_dir().join("turtle.db")).unwrap();

    let answer = healthz(&server).await;
    assert_eq!(answer.status, 503);
    assert_eq!(answer.body, r#"{"status":"fail","checks":{"database":"fail","data_directory":"ok"}}"#);
}

#[tokio::test]
async fn with_a_data_directory_it_cannot_write_to_turtle_answers_503_naming_only_it() {
    use std::os::unix::fs::PermissionsExt;
    let server = TestServer::start().await;
    let data_dir = server.data_dir().to_path_buf();
    std::fs::set_permissions(&data_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Root writes whatever the permissions say, as in some containers.
    let still_writable = std::fs::write(data_dir.join("probe"), b"").is_ok();
    let answer = healthz(&server).await;
    std::fs::set_permissions(&data_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    if still_writable {
        eprintln!("skipped: this user writes to a read-only directory");
        return;
    }
    assert_eq!(answer.status, 503);
    assert_eq!(answer.body, r#"{"status":"fail","checks":{"database":"ok","data_directory":"fail"}}"#);
}

#[tokio::test]
async fn the_health_check_leaves_nothing_behind_in_the_data_directory() {
    let server = TestServer::start().await;
    let listed = || {
        let mut names: Vec<_> = std::fs::read_dir(server.data_dir()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    };
    let before = listed();
    for _ in 0..3 {
        assert_eq!(healthz(&server).await.status, 200);
    }
    assert_eq!(listed(), before);
}

#[tokio::test]
async fn crawlers_of_a_public_turtle_are_kept_off_the_health_check() {
    let server = TestServer::start_public(Some("https://docs.example.org")).await;
    let robots = http::request(server.addr(), "GET", "/robots.txt", &[], "").await.body;
    assert!(robots.lines().any(|line| line == "Disallow: /healthz"), "{robots}");
}

#[tokio::test]
async fn turtle_health_exits_0_for_a_healthy_turtle_listening_on_every_address() {
    let server = TestServer::start_listening_on("0.0.0.0").await;
    let port = server.addr().port().to_string();
    let (output, opened_data_dir) = turtle_health(&[("TURTLE_HOST", "0.0.0.0"), ("TURTLE_PORT", &port)]).await;
    assert!(output.status.success(), "{}", printed(&output));
    assert!(!opened_data_dir);
    assert!(!printed(&output).contains("Starting Turtle"), "{}", printed(&output));
}

#[tokio::test]
async fn turtle_health_finds_the_port_in_port_as_turtle_does() {
    let server = TestServer::start().await;
    let port = server.addr().port().to_string();
    let (output, _) = turtle_health(&[("PORT", &port)]).await;
    assert!(output.status.success(), "{}", printed(&output));
}

#[tokio::test]
async fn turtle_health_exits_1_when_turtle_cannot_serve_and_says_what_failed() {
    let server = TestServer::start().await;
    std::fs::remove_file(server.data_dir().join("turtle.db")).unwrap();
    let port = server.addr().port().to_string();
    let (output, _) = turtle_health(&[("TURTLE_PORT", &port)]).await;
    assert_eq!(output.status.code(), Some(1), "{}", printed(&output));
    assert!(printed(&output).contains("database"), "{}", printed(&output));
}

#[tokio::test]
async fn turtle_health_exits_1_when_nothing_listens() {
    let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let (output, opened_data_dir) = turtle_health(&[("TURTLE_PORT", &closed.to_string())]).await;
    assert_eq!(output.status.code(), Some(1), "{}", printed(&output));
    assert!(!opened_data_dir);
}
