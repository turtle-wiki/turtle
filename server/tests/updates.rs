//! Updates, tested on data directories that earlier Releases really wrote:
//! the fixtures in `fixtures/updates`, one per Release from 0.6.0 on. The
//! current build is started on a copy of each, and what the Release left
//! there has to be there still and work. What a fixture holds is what
//! `scripts/make-update-fixture.sh` writes; `fixtures/updates/README.md`
//! says how each was made.
#![cfg(unix)]

mod support;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use support::{http, Member, TestServer};
use tempfile::TempDir;

/// The first Release with a fixture.
const FIRST: (u64, u64, u64) = (0, 6, 0);

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/updates")
}

/// The Releases that have a fixture, such as "v0.6.0".
fn releases_with_a_fixture() -> Vec<String> {
    let mut releases: Vec<String> = std::fs::read_dir(fixtures())
        .expect("reading the fixtures")
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    // In the order of the Releases, so v0.10.0 comes after v0.9.0.
    releases.sort_by_key(|release| (number(release), release.clone()));
    releases
}

/// "v0.6.0" or "0.6.0" as numbers; none for a Release with a suffix, such as "v1.0.0-rc.1".
fn number(release: &str) -> Option<(u64, u64, u64)> {
    let mut parts = release.trim_start_matches('v').split('.').map(str::parse::<u64>);
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor)), Some(Ok(patch)), None) => Some((major, minor, patch)),
        _ => None,
    }
}

#[test]
fn every_release_from_0_6_0_up_to_the_last_has_a_fixture() {
    let current = number(env!("CARGO_PKG_VERSION")).expect("the version in Cargo.toml is three numbers");
    let with_fixture = releases_with_a_fixture();
    assert!(with_fixture.contains(&"v0.6.0".to_string()) && with_fixture.contains(&"v0.7.0".to_string()), "{with_fixture:?}");
    // Every Release has its notes; the one this build becomes is not out yet.
    let notes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/releases");
    for entry in std::fs::read_dir(notes).expect("reading docs/releases") {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let Some(release) = name.strip_suffix(".md") else { continue };
        let Some(released) = number(release) else { continue };
        if released >= FIRST && released < current {
            assert!(
                with_fixture.iter().any(|fixture| fixture == release),
                "There is no fixture of {release}. Make it with `scripts/make-update-fixture.sh {release}`, as docs/releasing.md says."
            );
        }
    }
}

#[tokio::test]
async fn the_current_build_runs_on_the_data_directory_of_every_release_from_0_6_0_on() {
    // One after the other, so what a failing one says is not mixed with the next one's.
    let mut failed = Vec::new();
    for release in releases_with_a_fixture() {
        if tokio::spawn(update_from(release.clone())).await.is_err() {
            eprintln!("That was the update from {release}.");
            failed.push(release);
        }
    }
    assert!(failed.is_empty(), "the update failed from {failed:?}; what went wrong is above");
}

/// A copy of a fixture's data directory, so the fixture itself stays as the Release left it.
fn copy_of(data: &Path) -> TempDir {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap_or_else(|error| panic!("reading {}: {error}", from.display())) {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), &target).unwrap();
            }
        }
    }
    let copied = tempfile::tempdir().expect("creating a temporary data directory");
    copy(data, copied.path());
    copied
}

/// Makes what is in the Trash of this data directory deleted just now.
/// Turtle removes what has been there for more than 30 days when it starts,
/// so without this the fixture's Trash would be tested only in the month
/// after the fixture was made. The table is the one the fixture's own
/// Release wrote, so a later migration of it does not change this.
fn delete_what_is_in_the_trash_just_now(data: &Path) {
    let db = rusqlite::Connection::open(data.join("turtle.db")).expect("opening the copied database");
    let changed = db
        .execute("UPDATE trash SET trashed_at = CAST(strftime('%s', 'now') AS INTEGER)", [])
        .expect("moving the Trash to now");
    assert_eq!(changed, 1, "the fixture has one Page in the Trash");
}

/// The titles and kinds of a tree, to compare it whole.
fn outline(entries: &Value) -> Value {
    entries
        .as_array()
        .expect("a tree lists its entries")
        .iter()
        .map(|entry| json!({ "kind": entry["kind"], "title": entry["title"], "children": outline(&entry["children"]) }))
        .collect()
}

/// The ID of the Page or Folder with this title, wherever it is in the tree.
fn id_of(entries: &Value, title: &str) -> Option<String> {
    entries.as_array()?.iter().find_map(|entry| {
        if entry["title"] == title {
            entry["id"].as_str().map(str::to_string)
        } else {
            id_of(&entry["children"], title)
        }
    })
}

async fn markdown(member: &Member, page: &str) -> String {
    let read = member.call("get_page_markdown", json!({ "page_id": page })).await;
    read["markdown"].as_str().expect("a Page has Markdown").to_string()
}

/// A one-pixel PNG, in base64: the picture the fixture's Page shows.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";

/// Starts the current build on a copy of the fixture of `release` and checks
/// that everything the fixture holds is there and works.
async fn update_from(release: String) {
    let fixture = fixtures().join(&release);
    let credentials: Value = serde_json::from_str(
        &std::fs::read_to_string(fixture.join("credentials.json")).expect("a fixture has its credentials beside it"),
    )
    .expect("the credentials are JSON");
    let credential = |path: &str| {
        let value = credentials.pointer(path).and_then(Value::as_str);
        value.unwrap_or_else(|| panic!("the credentials of {release} hold {path}")).to_string()
    };
    let data = copy_of(&fixture.join("data"));
    delete_what_is_in_the_trash_just_now(data.path());

    let mut server = TestServer::start_on(data).await;
    let ada = server.sign_in_as(&credential("/ada/email"), &credential("/ada/password")).await;
    let grace = server.sign_in_as(&credential("/grace/email"), &credential("/grace/password")).await;

    // The Areas and their trees.
    let areas = ada.call("list_areas", json!({})).await;
    let area = |name: &str| {
        let found = areas["areas"].as_array().unwrap().iter().find(|area| area["name"] == name);
        found.unwrap_or_else(|| panic!("there is no Area {name}: {areas}"))["id"].as_str().unwrap().to_string()
    };
    let (platform, handbook) = (area("Platform"), area("Handbook"));
    let tree = ada.call("get_tree", json!({ "area_id": platform })).await;
    let page = |title: &str| json!({ "kind": "page", "title": title, "children": [] });
    assert_eq!(
        outline(&tree["entries"]),
        json!([
            { "kind": "folder", "title": "Runbooks", "children": [
                { "kind": "page", "title": "Deploying to production", "children": [page("Rollback")] },
            ] },
            page("Glossary"),
            page("Incident notes"),
        ]),
        "{release}"
    );
    assert_eq!(tree["trash"], 1, "{release}");
    let handbook_tree = ada.call("get_tree", json!({ "area_id": handbook })).await;
    assert_eq!(outline(&handbook_tree["entries"]), json!([page("Welcome")]), "{release}");
    let in_platform = |title: &str| id_of(&tree["entries"], title).unwrap();
    let (deploying, rollback, glossary, incidents) =
        (in_platform("Deploying to production"), in_platform("Rollback"), in_platform("Glossary"), in_platform("Incident notes"));
    let welcome = id_of(&handbook_tree["entries"], "Welcome").unwrap();

    // The Attachments, with their bytes, through the operation and the download.
    let attachments = ada.call("list_attachments", json!({ "id": deploying })).await;
    let attachments = attachments["attachments"].as_array().unwrap();
    let names: Vec<&str> = attachments.iter().map(|attachment| attachment["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["pipeline.png", "checklist.txt"], "{release}");
    let picture = ada.call("read_attachment", json!({ "id": attachments[0]["id"] })).await;
    assert_eq!(picture["content"], PIXEL, "{release}");
    let picture_url = attachments[0]["url"].as_str().unwrap();
    let checklist_url = attachments[1]["url"].as_str().unwrap();
    let checklist = http::request(server.addr(), "GET", checklist_url, &[("Cookie", &ada.cookie)], "").await;
    assert_eq!((checklist.status, checklist.body.as_str()), (200, "Check the canary first.\n"), "{release}");

    // The Pages' content, as Markdown.
    let first_draft = format!("## Steps\n\n1. Check the terms in the [Glossary](turtle:{glossary}).\n2. Release a canary.\n");
    let second_draft = format!(
        "## Steps\n\n1. Check the terms in the [Glossary](turtle:{glossary}).\n2. Release a canary and run the smoke tests.\n3. If it fails, follow [Rollback](turtle:{rollback}).\n\n![The pipeline](<{picture_url}>)\n\nState: :status[ON TRACK]{{color=green}}\n"
    );
    let as_released = format!("{second_draft}\n## After the release\n\n- [x] Tell the team.\n- [ ] Close the release ticket.\n");
    assert_eq!(markdown(&ada, &deploying).await, as_released, "{release}");
    let go_back = format!("Go back to [Deploying to production](turtle:{deploying}) and release the previous version.\n");
    assert_eq!(markdown(&ada, &rollback).await, go_back, "{release}");
    assert_eq!(
        markdown(&ada, &glossary).await,
        "| Term | Meaning |\n| --- | --- |\n| Rollback | Going back to the last release |\n| Canary | A release to a few first |\n",
        "{release}"
    );
    let on_call = "Only the people on call read this.\n\n> Keep customer names out of these notes.\n";
    assert_eq!(markdown(&ada, &incidents).await, on_call, "{release}");
    assert_eq!(
        markdown(&ada, &welcome).await,
        "## How we work\n\nWe write things down, **briefly** and in `plain` words.\n\n```sh\nscripts/check.sh\n```\n",
        "{release}"
    );

    // The Versions, with their authors: Ada wrote two, an Agent through her Token the third.
    let versions = ada.call("list_versions", json!({ "page_id": deploying })).await;
    let recorded: Vec<Value> = versions["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|version| json!({ "number": version["number"], "authors": version["authors"] }))
        .collect();
    let ada_id = ada.id().await;
    let by_ada = json!([{ "kind": "member", "id": ada_id, "name": "Ada Example" }]);
    let by_agent = json!([{ "kind": "agent_for_member", "member_id": ada_id, "member_name": "Ada Example", "name": "Fixture agent" }]);
    assert_eq!(
        recorded,
        [
            json!({ "number": 3, "authors": by_agent }),
            json!({ "number": 2, "authors": by_ada }),
            json!({ "number": 1, "authors": by_ada }),
        ],
        "{release}"
    );
    let first = ada.call("get_version", json!({ "page_id": deploying, "number": 1 })).await;
    assert_eq!(first["markdown"], first_draft, "{release}");
    let second = ada.call("get_version", json!({ "page_id": deploying, "number": 2 })).await;
    assert_eq!(second["markdown"], second_draft, "{release}");

    // The Tags.
    let read = ada.call("get_page", json!({ "id": deploying })).await;
    assert_eq!(read["tags"], json!(["ops", "release"]), "{release}");
    let in_use = ada.call("list_tags", json!({})).await;
    let mut in_use: Vec<&str> = in_use["tags"].as_array().unwrap().iter().map(|tag| tag.as_str().unwrap()).collect();
    in_use.sort();
    assert_eq!(in_use, ["ops", "reference", "release"], "{release}");

    // The Comment.
    let comments = ada.call("list_comments", json!({ "page_id": deploying })).await;
    let threads = comments["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1, "{release}: {comments}");
    assert_eq!(threads[0]["comments"][0]["markdown"], "Is the canary step still right?\n", "{release}");
    assert_eq!(threads[0]["comments"][0]["author"], by_ada[0], "{release}");

    // The Grant on a Page of its own: Grace reads that Page and nothing else of the Area.
    let grants = ada.call("list_grants", json!({ "area_id": platform, "entry_id": incidents })).await;
    let held: Vec<Value> = grants["grants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|grant| json!({ "name": grant["name"], "role": grant["role"], "area_admin": grant["area_admin"] }))
        .collect();
    assert_eq!(
        held,
        [
            json!({ "name": "Ada Example", "role": "admin", "area_admin": true }),
            json!({ "name": "Grace Example", "role": "read", "area_admin": false }),
        ],
        "{release}"
    );
    assert_eq!(markdown(&grace, &incidents).await, on_call, "{release}");
    let (hidden, _) = grace.try_call("get_page_markdown", json!({ "page_id": glossary })).await;
    assert_eq!(hidden, 404, "{release}");

    // The Token still authenticates.
    let bearer = format!("Bearer {}", credential("/token"));
    let through_token = http::request(
        server.addr(),
        "POST",
        "/api/get_page_markdown",
        &[("Content-Type", "application/json"), ("Authorization", &bearer)],
        &json!({ "page_id": rollback }).to_string(),
    )
    .await;
    assert_eq!(through_token.status, 200, "{release}: {}", through_token.body);
    let through_token: Value = serde_json::from_str(&through_token.body).unwrap();
    assert_eq!(through_token["markdown"], go_back, "{release}");

    // Search finds a Page, once the index is read or, where its layout changed since, rebuilt.
    let started = Instant::now();
    loop {
        let found = ada.call("search", json!({ "query": "smoke" })).await;
        let titles: Vec<&str> = found["results"].as_array().unwrap().iter().map(|result| result["title"].as_str().unwrap()).collect();
        if titles == ["Deploying to production"] {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "{release}: smoke did not find the Page: {found}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // What was in the Trash is there and comes back as it was.
    let trash = ada.call("get_trash", json!({ "area_id": platform })).await;
    let deleted = trash["entries"].as_array().unwrap();
    assert_eq!(deleted.len(), 1, "{release}: {trash}");
    assert_eq!((&deleted[0]["title"], &deleted[0]["deleted_by"]), (&json!("Old plan"), &by_ada[0]), "{release}");
    ada.call("restore_from_trash", json!({ "id": deleted[0]["id"] })).await;
    let old_plan = deleted[0]["id"].as_str().unwrap();
    assert_eq!(markdown(&ada, old_plan).await, "This plan was replaced by the runbooks.\n", "{release}");

    // A Page can still be edited, in the editor and through an operation.
    let editor = server.connect(&ada, &rollback).await;
    editor.wait_until("the stored content has arrived", |content| content.paragraphs.len() == 1).await;
    editor.append_paragraph("Then tell the team.");
    let observer = server.connect(&ada, &rollback).await;
    observer.wait_until("the server has the change", |content| content.paragraphs.len() == 2).await;
    editor.disconnect().await;
    observer.disconnect().await;
    assert_eq!(markdown(&ada, &rollback).await, format!("{go_back}\nThen tell the team.\n"), "{release}");
    let appended = ada.call("append_to_page", json!({ "page_id": deploying, "markdown": "Written after the update." })).await;
    assert_eq!(appended["version"]["number"], 4, "{release}");
    assert_eq!(markdown(&ada, &deploying).await, format!("{as_released}\nWritten after the update.\n"), "{release}");

    server.stop().await;
}
