//! The health check for monitoring: `GET /healthz` says whether Turtle can
//! serve, to anyone, since a load balancer or Uptime Kuma signs in to
//! nothing; and `turtle health` asks a running Turtle for it, for the
//! container image, which has no shell or `curl`.
//!
//! Anyone may call it, so it says which check failed and nothing more: no
//! Release number, path, count or error text. It never waits on the core's
//! connection, which a long Import holds.

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// How long a check may take before it counts as failed: a database or disk
/// that slow cannot serve either.
const CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// How long `turtle health` waits for an answer. Longer than a check may
/// take, shorter than the image's `HEALTHCHECK` timeout.
const ASK_TIMEOUT: Duration = Duration::from_secs(5);

/// What the checks look at: the database file and the data directory.
struct Checked {
    database: PathBuf,
    data_dir: PathBuf,
}

pub fn router(data_dir: &Path, database: &Path) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .with_state(Arc::new(Checked { database: database.to_path_buf(), data_dir: data_dir.to_path_buf() }))
}

async fn healthz(State(checked): State<Arc<Checked>>) -> Response {
    let (database, data_directory) = tokio::join!(
        within_timeout({
            let database = checked.database.clone();
            move || database_answers(&database)
        }),
        within_timeout({
            let data_dir = checked.data_dir.clone();
            move || data_dir_writable(&data_dir)
        }),
    );
    let serves = database && data_directory;
    let report = Report { status: word(serves), checks: Checks { database: word(database), data_directory: word(data_directory) } };
    let status = if serves { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (
        status,
        [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")],
        serde_json::to_string(&report).unwrap_or_default(),
    )
        .into_response()
}

/// What `/healthz` answers, in this order: whether Turtle can serve, then
/// each check, `ok` or `fail`.
#[derive(Serialize)]
struct Report {
    status: &'static str,
    checks: Checks,
}

#[derive(Serialize)]
struct Checks {
    database: &'static str,
    data_directory: &'static str,
}

fn word(ok: bool) -> &'static str {
    if ok { "ok" } else { "fail" }
}

/// Runs a check off the async workers; one that errs, panics or takes too
/// long has failed, and what went wrong is logged, not answered.
async fn within_timeout(check: impl FnOnce() -> anyhow::Result<()> + Send + 'static) -> bool {
    match tokio::time::timeout(CHECK_TIMEOUT, tokio::task::spawn_blocking(check)).await {
        Ok(Ok(Ok(()))) => true,
        Ok(Ok(Err(error))) => {
            eprintln!("health check failed: {error:#}");
            false
        }
        Ok(Err(error)) => {
            eprintln!("health check panicked: {error}");
            false
        }
        Err(_) => {
            eprintln!("health check took longer than {} seconds", CHECK_TIMEOUT.as_secs());
            false
        }
    }
}

/// SQLite answers a query on a connection of the check's own, read-only, so
/// it neither waits for the core's connection nor writes. The database is in
/// WAL mode, so a writer such as an Import does not hold up a reader.
fn database_answers(database: &Path) -> anyhow::Result<()> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.busy_timeout(CHECK_TIMEOUT)?;
    let _schema: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(())
}

/// The data directory takes a new file. Only creating one tells for certain:
/// permissions do not say what a read-only mount, the user Turtle runs as or
/// a full inode table allow. The file is empty and removed at once.
fn data_dir_writable(data_dir: &Path) -> anyhow::Result<()> {
    let mut suffix = [0u8; 8];
    getrandom::fill(&mut suffix).map_err(|error| anyhow::anyhow!("{error}"))?;
    let suffix: String = suffix.iter().map(|byte| format!("{byte:02x}")).collect();
    let probe = data_dir.join(format!(".health-check-{suffix}"));
    std::fs::OpenOptions::new().write(true).create_new(true).open(&probe)?;
    std::fs::remove_file(&probe)?;
    Ok(())
}

/// `turtle health`: asks the Turtle listening where this one would for its
/// health check, says what it answered in one line, and whether it can
/// serve.
pub fn ask(listening: SocketAddr) -> bool {
    let address = reachable(listening);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(ASK_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    let mut answer = match agent.get(format!("http://{address}/healthz")).call() {
        Ok(answer) => answer,
        Err(error) => {
            println!("Turtle did not answer at http://{address}: {error}");
            return false;
        }
    };
    let status = answer.status();
    let body: Option<Value> = answer.body_mut().read_json().ok();
    if status == ureq::http::StatusCode::OK {
        println!("Turtle can serve.");
        return true;
    }
    let failed: Vec<&str> = body
        .as_ref()
        .and_then(|body| body.get("checks")?.as_object())
        .map(|checks| checks.iter().filter(|(_, ok)| ok.as_str() != Some("ok")).map(|(name, _)| name.as_str()).collect())
        .unwrap_or_default();
    if failed.is_empty() {
        println!("Turtle cannot serve: http://{address}/healthz answered {status}.");
    } else {
        println!("Turtle cannot serve: the {} check failed.", failed.join(" and the "));
    }
    false
}

/// Turtle listening on every address is reached through loopback.
fn reachable(listening: SocketAddr) -> SocketAddr {
    let ip = match listening.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
        IpAddr::V6(ip) if ip.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
        ip => ip,
    };
    SocketAddr::new(ip, listening.port())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn the_database_check_answers_while_another_connection_writes() {
        let data_dir = tempfile::tempdir().unwrap();
        let database = crate::store::database_in(data_dir.path()).unwrap();
        let mut db = crate::store::open(&database).unwrap();
        // As an Import does: a transaction that writes and stays open.
        let writing = db.transaction().unwrap();
        writing.execute("CREATE TABLE held (id INTEGER)", []).unwrap();

        let started = Instant::now();
        database_answers(&database).unwrap();
        assert!(started.elapsed() < Duration::from_millis(500), "{:?}", started.elapsed());
        writing.rollback().unwrap();
    }

    #[test]
    fn turtle_on_every_address_is_asked_through_loopback() {
        assert_eq!(reachable("0.0.0.0:4100".parse().unwrap()), "127.0.0.1:4100".parse().unwrap());
        assert_eq!(reachable("[::]:4100".parse().unwrap()), "[::1]:4100".parse().unwrap());
        assert_eq!(reachable("192.0.2.7:80".parse().unwrap()), "192.0.2.7:80".parse().unwrap());
    }
}
