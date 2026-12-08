//! The health check monitoring calls: `GET /healthz`, without signing in,
//! answers whether Turtle can serve, and `turtle health` asks a running
//! Turtle so the container image, which has no shell or `curl`, can.
//!
//! Anyone can call it, so it says which check failed and nothing more: no
//! Release, path, count or error text. It never waits on the core's
//! connection, which a long import holds, and writes nothing to the database.

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use rusqlite::{Connection, OpenFlags};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

/// How long the checks together may take before they count as failed.
const CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// How long reading the database waits for a lock, such as during a
/// checkpoint; well within `CHECK_TIMEOUT`.
const DATABASE_BUSY_TIMEOUT: Duration = Duration::from_millis(1000);

/// How long `turtle health` waits for the server to answer.
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// Where Turtle keeps everything, to check it.
#[derive(Clone)]
struct Checked {
    data_dir: Arc<PathBuf>,
    database: Arc<PathBuf>,
    /// One check at a time: anyone may call `/healthz`, and a check stuck on
    /// a hanging disk keeps its blocking thread after its answer is sent, so
    /// without this a flood of calls would take every blocking thread that
    /// imports and exports need.
    running: Arc<Semaphore>,
}

pub fn router(data_dir: PathBuf, database: PathBuf) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .with_state(Checked {
            data_dir: Arc::new(data_dir),
            database: Arc::new(database),
            running: Arc::new(Semaphore::new(1)),
        })
}

/// The outcome of each check.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Health {
    database: bool,
    data_directory: bool,
}

impl Health {
    const FAILED: Health = Health { database: false, data_directory: false };

    fn ok(self) -> bool {
        self.database && self.data_directory
    }

    fn body(self) -> String {
        let word = |ok: bool| if ok { "ok" } else { "fail" };
        format!(
            r#"{{"status":"{}","checks":{{"database":"{}","data_directory":"{}"}}}}"#,
            word(self.ok()),
            word(self.database),
            word(self.data_directory),
        )
    }
}

async fn healthz(State(checked): State<Checked>) -> Response {
    let health = tokio::time::timeout(CHECK_TIMEOUT, check(checked)).await.unwrap_or(Health::FAILED);
    let status = if health.ok() { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (status, [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")], health.body()).into_response()
}

/// Runs the checks once the one before has finished. A check that hangs, on
/// a stuck disk say, is left to finish on its own and keeps the turn until
/// then, so the calls after it fail by the timeout instead of piling up.
async fn check(checked: Checked) -> Health {
    let Ok(turn) = checked.running.clone().acquire_owned().await else { return Health::FAILED };
    let work = tokio::task::spawn_blocking(move || {
        let _turn = turn;
        Health { database: database_answers(&checked.database), data_directory: directory_writable(&checked.data_dir) }
    });
    match work.await {
        Ok(health) => health,
        Err(error) => {
            eprintln!("the health check panicked: {error}");
            Health::FAILED
        }
    }
}

/// Whether the database can be read, through a connection of its own: the
/// database is in WAL mode, so a reader is not held up by a writer, such as
/// an import. A fresh connection each time, so a database file that went
/// away is noticed rather than read from a file still held open.
fn database_answers(database: &Path) -> bool {
    let read = || -> rusqlite::Result<i64> {
        let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        db.busy_timeout(DATABASE_BUSY_TIMEOUT)?;
        db.query_row("PRAGMA user_version", [], |row| row.get(0))
    };
    match read() {
        // A file that is no database at all has none.
        Ok(version) => version > 0,
        Err(error) => {
            eprintln!("the health check cannot read the database: {error}");
            false
        }
    }
}

/// Whether a file can be created in the data directory. Its permissions
/// alone do not tell, as with a file system mounted read-only, so an empty
/// file is created and removed at once; nothing is left behind.
fn directory_writable(data_dir: &Path) -> bool {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let probe = data_dir.join(format!(".health-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).and_then(|file| {
        drop(file);
        std::fs::remove_file(&probe)
    });
    match written {
        Ok(()) => true,
        Err(error) => {
            eprintln!("the health check cannot write to the data directory: {error}");
            false
        }
    }
}

/// `turtle health`: calls `/healthz` on the Turtle these settings describe,
/// says in one line how it is, and tells whether it is healthy. Opens no
/// data directory.
pub fn call(host: IpAddr, port: u16) -> bool {
    // Listening on every address, Turtle is reached through loopback.
    let host = match host {
        IpAddr::V4(address) if address.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
        IpAddr::V6(address) if address.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
        address => address,
    };
    let address = SocketAddr::new(host, port);
    match ask(address) {
        Ok((200, _)) => {
            println!("Turtle at http://{address} is healthy.");
            true
        }
        Ok((status, body)) => {
            let failed = failed_checks(&body);
            if failed.is_empty() {
                println!("Turtle at http://{address} is not healthy: /healthz answered {status}.");
            } else {
                println!("Turtle at http://{address} is not healthy: the {} check failed.", failed.join(" and "));
            }
            false
        }
        Err(error) => {
            println!("Turtle does not answer at http://{address}: {error}");
            false
        }
    }
}

/// The status and body `/healthz` answers with.
fn ask(address: SocketAddr) -> std::io::Result<(u16, String)> {
    // One deadline for the whole call, so an answer that trickles in slowly
    // cannot keep it going past `CALL_TIMEOUT`.
    let deadline = Instant::now() + CALL_TIMEOUT;
    let left = || {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::TimedOut, "no answer within 5 seconds"))
    };
    let mut stream = TcpStream::connect_timeout(&address, left()?)?;
    stream.set_write_timeout(Some(left()?))?;
    write!(stream, "GET /healthz HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n")?;
    let mut response = Vec::new();
    let mut chunk = [0; 4096];
    while response.len() < 64 * 1024 {
        stream.set_read_timeout(Some(left()?))?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => response.extend_from_slice(&chunk[..read]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let response = String::from_utf8_lossy(&response);
    let status = response
        .split_whitespace()
        .nth(1)
        .and_then(|status| status.parse().ok())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "the answer is not HTTP"))?;
    let body = response.split_once("\r\n\r\n").map(|(_, body)| body.to_string()).unwrap_or_default();
    Ok((status, body))
}

/// The names of the checks a `/healthz` body says failed.
fn failed_checks(body: &str) -> Vec<String> {
    let Ok(body) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let Some(checks) = body["checks"].as_object() else { return Vec::new() };
    checks.iter().filter(|(_, outcome)| *outcome != "ok").map(|(name, _)| name.replace('_', " ")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_database_answers_while_another_connection_holds_a_write_transaction() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::store::database_in(dir.path()).unwrap();
        let mut writer = crate::store::open(&path).unwrap();
        // As an import holds the core's connection for its whole run.
        let held = writer.transaction().unwrap();
        held.execute("CREATE TABLE held (id INTEGER)", []).unwrap();

        let started = std::time::Instant::now();
        assert!(database_answers(&path));
        assert!(started.elapsed() < Duration::from_millis(500), "took {:?}", started.elapsed());
        held.rollback().unwrap();
    }

    #[tokio::test]
    async fn a_check_waits_for_the_one_still_running_instead_of_starting_another() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::store::database_in(dir.path()).unwrap();
        crate::store::open(&path).unwrap();
        let checked = Checked {
            data_dir: Arc::new(dir.path().to_path_buf()),
            database: Arc::new(path),
            running: Arc::new(Semaphore::new(1)),
        };
        // As a check stuck on a hanging disk keeps its turn.
        let stuck = checked.running.clone().acquire_owned().await.unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(200), check(checked.clone())).await.is_err());
        drop(stuck);
        assert!(check(checked).await.ok());
    }

    #[test]
    fn turtle_health_gives_up_on_an_answer_that_trickles_in_past_the_timeout() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            // A byte every second: no single read waits long.
            for _ in 0..10 {
                if stream.write_all(b" ").is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        let started = Instant::now();
        assert!(ask(address).is_err());
        assert!(started.elapsed() < CALL_TIMEOUT + Duration::from_secs(1), "took {:?}", started.elapsed());
    }

    #[test]
    fn a_file_that_is_no_database_does_not_answer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("turtle.db");
        std::fs::write(&path, b"not a database").unwrap();
        assert!(!database_answers(&path));
        assert!(!database_answers(&dir.path().join("missing.db")));
    }
}
