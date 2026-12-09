//! A Page's Comments as an Export carries them when asked to, and as an
//! import brings them back: the file `_comments.json` in the Page's
//! directory, beside `_attachments`. It is JSON, so the import reads it
//! exactly, and the Page's Markdown stays free of Comments (ADR-0011).
//!
//! The file holds the Threads, oldest first, each with its Comments in the
//! order they were written: their Markdown, who wrote them, when, whether
//! and when the Thread was resolved, and for a Thread about a passage the
//! text it quoted. Where a passage is, is not in it: positions belong to the
//! document they were made in, so an import finds the passage by its text.

use super::comments;
use super::import::{record, Target};
use super::{accounts, Core, OpError, Principal};
use crate::model::Block;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The file in a Page's directory that holds its Comments.
pub(super) const FILE_NAME: &str = "_comments.json";

/// The format written. A file saying a later one is not read.
const FORMAT: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct File {
    format: u32,
    /// The oldest first.
    threads: Vec<FileThread>,
}

#[derive(Debug, Serialize, Deserialize)]
struct FileThread {
    /// When it was resolved; left out while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resolved_at: Option<String>,
    /// The text of the passage it is about; left out for a Thread about the whole Page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quote: Option<String>,
    /// The Comment that started it first, then the replies in the order they were written.
    comments: Vec<FileComment>,
}

#[derive(Debug, Serialize, Deserialize)]
struct FileComment {
    /// In UTC, as `2026-12-04T12:13:14Z`.
    written_at: String,
    /// When its author last changed its text; left out for a Comment that
    /// reads as it was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edited_at: Option<String>,
    /// Left out once it is deleted or its author was removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    author: Option<FileAuthor>,
    /// Deleted while replies follow it: it keeps its place without text or author.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    deleted: bool,
    /// A link to a Page in the Export is a relative path, as in a Page's file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    markdown: String,
}

/// Who wrote a Comment. An ID is left out where the author had no account
/// in the Turtle that exported it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum FileAuthor {
    Member {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        name: String,
    },
    /// An Agent acting for a person; `name` is the Agent's.
    AgentForMember {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        member_id: Option<String>,
        member_name: String,
    },
    /// A standalone Agent.
    Agent {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        name: String,
    },
}

/// The Comments of a Page as its `_comments.json`, as `reader` is shown
/// them; none when it has no Thread. `point` turns what a Comment refers to
/// in the Export into a relative path.
pub(super) fn exported(core: &Core, reader: &Principal, page_id: &str, point: &dyn Fn(&mut [Block])) -> Result<Option<String>, OpError> {
    let db = core.db();
    let threads: Vec<(String, Option<i64>, Option<String>)> = db
        .prepare("SELECT id, resolved_at, quote FROM comment_threads WHERE page_id = ?1 ORDER BY started_at, rowid")?
        .query_map([page_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    if threads.is_empty() {
        return Ok(None);
    }
    let mut file = File { format: FORMAT, threads: Vec::new() };
    for (thread_id, resolved_at, quote) in threads {
        let mut written = Vec::new();
        for comment in comments::stored_comments(&db, &thread_id)? {
            let markdown = if comment.deleted {
                String::new()
            } else {
                let mut blocks = crate::markdown::from_markdown(&comment.markdown);
                point(&mut blocks);
                comments::markdown_for(&db, reader, &blocks)?.trim_end().to_string()
            };
            written.push(FileComment {
                written_at: time_written(comment.written_at),
                edited_at: comment.edited_at.filter(|_| !comment.deleted).map(time_written),
                author: author_of(&comment),
                deleted: comment.deleted,
                markdown,
            });
        }
        file.threads.push(FileThread { resolved_at: resolved_at.map(time_written), quote, comments: written });
    }
    let mut json = serde_json::to_string_pretty(&file).map_err(anyhow::Error::from)?;
    json.push('\n');
    Ok(Some(json))
}

fn author_of(comment: &comments::Stored) -> Option<FileAuthor> {
    use super::versions::Author;
    use comments::NamedAuthor;
    match (&comment.author, &comment.named_author) {
        (Some(Author::Member { id, name }), _) => Some(FileAuthor::Member { id: Some(id.clone()), name: name.clone() }),
        (Some(Author::AgentForMember { name, member_id, member_name }), _) => Some(FileAuthor::AgentForMember {
            name: name.clone(),
            member_id: Some(member_id.clone()),
            member_name: member_name.clone(),
        }),
        (Some(Author::Agent { id, name }), _) => Some(FileAuthor::Agent { id: Some(id.clone()), name: name.clone() }),
        (None, Some(NamedAuthor::Member { name })) => Some(FileAuthor::Member { id: None, name: name.clone() }),
        (None, Some(NamedAuthor::AgentForMember { name, member_name })) => {
            Some(FileAuthor::AgentForMember { name: name.clone(), member_id: None, member_name: member_name.clone() })
        }
        (None, Some(NamedAuthor::Agent { name })) => Some(FileAuthor::Agent { id: None, name: name.clone() }),
        (None, None) => None,
    }
}

/// The Comments of a Page as an import read them from its `_comments.json`.
pub(in crate::ops) struct IncomingComments {
    /// The file's path in the ZIP, which problems name.
    pub path: String,
    /// What the links in the Comments point to, by the address they are written with.
    pub links: HashMap<String, Target>,
    pub threads: Vec<IncomingThread>,
}

pub(in crate::ops) struct IncomingThread {
    resolved_at: Option<i64>,
    quote: Option<String>,
    pub comments: Vec<IncomingComment>,
}

pub(in crate::ops) struct IncomingComment {
    written_at: i64,
    edited_at: Option<i64>,
    author: Option<FileAuthor>,
    deleted: bool,
    pub content: Vec<Block>,
}

/// The import that writes Comments.
pub(in crate::ops) struct Importing<'a> {
    pub import_id: &'a str,
    /// Whether its Comments go to the accounts here that have their authors'
    /// IDs: only where an Admin of the Area imports.
    pub gives_to_accounts: bool,
}

/// Reads a `_comments.json`: its Threads, and what is wrong with each one
/// that cannot be read, as a sentence. Fails, with the sentence to tell,
/// when the whole file is not one Turtle wrote.
pub(in crate::ops) fn read(content: &[u8]) -> Result<(Vec<IncomingThread>, Vec<String>), String> {
    let file: File = serde_json::from_slice(content)
        .map_err(|_| "It is not a file of Comments as Turtle exports them, so the Comments of its Page were left out.".to_string())?;
    if file.format > FORMAT {
        return Err("It was written by a newer Turtle than this one, so the Comments of its Page were left out. Update Turtle and import again.".into());
    }
    let mut threads = Vec::new();
    let mut problems = Vec::new();
    for thread in file.threads {
        match read_thread(thread) {
            Ok(Some(thread)) => threads.push(thread),
            Ok(None) => {}
            Err(time) => problems.push(format!(
                "A Thread in it was left out: \u{201c}{}\u{201d} is not a time such as 2026-12-04T12:13:14Z.",
                comments::shortened(&time, 40)
            )),
        }
    }
    Ok((threads, problems))
}

/// A Thread as an import takes it; none for one with nothing left in it.
/// Fails with the time that is not one.
fn read_thread(thread: FileThread) -> Result<Option<IncomingThread>, String> {
    let time = |text: &str| time_read(text).ok_or_else(|| text.to_string());
    let mut read = Vec::new();
    for (index, comment) in thread.comments.into_iter().enumerate() {
        // Only the Comment that started a Thread keeps its place once deleted.
        if comment.deleted && index > 0 {
            continue;
        }
        // A reply is dated no earlier than what it answers, so the Thread keeps the file's order.
        let written_at = time(&comment.written_at)?.max(read.last().map_or(i64::MIN, |before: &IncomingComment| before.written_at));
        let edited_at = match comment.edited_at.as_deref().filter(|_| !comment.deleted) {
            Some(edited_at) => Some(time(edited_at)?),
            None => None,
        };
        read.push(IncomingComment {
            written_at,
            edited_at,
            author: comment.author.filter(|_| !comment.deleted),
            deleted: comment.deleted,
            content: if comment.deleted { Vec::new() } else { crate::markdown::from_markdown(comment.markdown.trim()) },
        });
    }
    if !read.iter().any(|comment| !comment.deleted) {
        return Ok(None);
    }
    Ok(Some(IncomingThread {
        resolved_at: thread.resolved_at.as_deref().map(time).transpose()?,
        quote: thread.quote.map(|quote| quote.trim().to_string()).filter(|quote| !quote.is_empty()),
        comments: read,
    }))
}

/// Writes the Threads an import read onto a Page it created, once the Page
/// has its content, and returns what was left out, as sentences. Nobody is
/// mailed and no Thread waits for anyone. Each Comment points at the import
/// that wrote it. Where an Admin of the Area imports, an account here with
/// the ID a Comment's author had is its author; otherwise, and for anyone
/// else's import, the Comment keeps the name and belongs to nobody, so
/// nobody who may only write puts words in someone's mouth. A passage is
/// found by its text where that stands exactly once in the Page; otherwise
/// the Thread keeps the text it quoted, no longer in the Page.
pub(in crate::ops) fn write(core: &Core, page_id: &str, threads: Vec<IncomingThread>, by: &Importing) -> Result<Vec<String>, OpError> {
    let mut problems = Vec::new();
    let mut to_write = Vec::new();
    for thread in threads {
        // Checked like a new Comment's text, which also makes it the Markdown Turtle keeps.
        let checked: Result<Vec<String>, OpError> = thread
            .comments
            .iter()
            .map(|comment| match comment.deleted {
                true => Ok(String::new()),
                false => comments::valid_text(&crate::markdown::to_markdown(&comment.content)).map(|blocks| crate::markdown::to_markdown(&blocks)),
            })
            .collect();
        match checked {
            Ok(markdown) => to_write.push((thread, markdown)),
            Err(OpError::InvalidInput(message)) => problems.push(format!("A Thread in it was left out: {message}")),
            Err(error) => return Err(error),
        }
    }
    // The Page's document is read before the database is held, so neither waits for the other.
    let quoted = to_write.iter().any(|(thread, _)| thread.quote.is_some());
    let passages: Vec<Option<FoundPassage>> = if quoted {
        let open = core.live().open(page_id)?;
        let reading = crate::passage::Reading::of(&open.doc);
        to_write
            .iter()
            .map(|(thread, _)| {
                let quote = thread.quote.as_deref()?;
                let mut found = reading.find(quote);
                let (start, end) = match found.len() {
                    1 => found.remove(0).anchor.encode(),
                    // Positions that are none: the passage is no longer in the Page.
                    _ => (Vec::new(), Vec::new()),
                };
                Some((comments::shortened(quote, comments::MAX_QUOTE_LENGTH - 1), start, end))
            })
            .collect()
    } else {
        to_write.iter().map(|_| None).collect()
    };
    let db = core.db();
    let transaction = db.unchecked_transaction()?;
    let exists = |table: &str, id: &str| -> rusqlite::Result<bool> {
        if !by.gives_to_accounts {
            return Ok(false);
        }
        transaction.query_row(&format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"), [id], |row| row.get(0))
    };
    for ((thread, markdown), passage) in to_write.into_iter().zip(passages) {
        let thread_id = accounts::random_hex(16)?;
        let (quote, start, end) = match passage {
            Some((quote, start, end)) => (Some(quote), Some(start), Some(end)),
            None => (None, None, None),
        };
        transaction.execute(
            "INSERT INTO comment_threads (id, page_id, started_at, resolved_at, quote, passage_start, passage_end)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![thread_id, page_id, thread.comments[0].written_at, thread.resolved_at, quote, start, end],
        )?;
        for (comment, markdown) in thread.comments.into_iter().zip(markdown) {
            // Who it is by: an account here, or else the name alone; without a name, nobody.
            let (mut member_id, mut agent_id, mut agent, mut author_name) = (None, None, String::new(), None);
            let named = |name: &str| !name.trim().is_empty();
            match comment.author {
                Some(FileAuthor::Member { id, name }) => match id {
                    Some(id) if exists("members", &id)? => member_id = Some(id),
                    _ if named(&name) => author_name = Some(name),
                    _ => {}
                },
                Some(FileAuthor::AgentForMember { name, member_id: id, member_name }) => match id {
                    Some(id) if exists("members", &id)? => {
                        agent = name;
                        member_id = Some(id);
                    }
                    _ if named(&member_name) => {
                        agent = name;
                        author_name = Some(member_name);
                    }
                    _ => {}
                },
                Some(FileAuthor::Agent { id, name }) => match id {
                    Some(id) if exists("agents", &id)? => agent_id = Some(id),
                    _ if named(&name) => {
                        agent = name;
                        author_name = Some(String::new());
                    }
                    _ => {}
                },
                None => {}
            }
            transaction.execute(
                "INSERT INTO comments (id, thread_id, markdown, written_at, member_id, agent_id, agent, author_name, deleted_at, import_id, edited_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                rusqlite::params![
                    accounts::random_hex(16)?,
                    thread_id,
                    markdown,
                    comment.written_at,
                    member_id,
                    agent_id,
                    agent,
                    author_name,
                    comment.deleted.then(|| core.now()),
                    by.import_id,
                    comment.edited_at,
                ],
            )?;
        }
    }
    transaction.commit()?;
    Ok(problems)
}

/// The passage of an imported Thread: the text it quoted, and where that
/// stands in the Page, as two positions; none of either when it is not there.
type FoundPassage = (String, Vec<u8>, Vec<u8>);

/// A time as the file writes it: in UTC, to the second.
fn time_written(seconds: i64) -> String {
    let of_day = seconds.rem_euclid(86_400);
    format!("{}T{:02}:{:02}:{:02}Z", record::date_of(seconds), of_day / 3600, of_day % 3600 / 60, of_day % 60)
}

/// The seconds since the Unix epoch of a time as the file writes it.
fn time_read(text: &str) -> Option<i64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let number = |part: &str, digits: usize| (part.len() == digits && part.bytes().all(|byte| byte.is_ascii_digit())).then(|| part.parse::<i64>().ok()).flatten();
    let mut date = date.split('-');
    let (year, month, day) = (number(date.next()?, 4)?, number(date.next()?, 2)?, number(date.next()?, 2)?);
    let mut time = time.split(':');
    let (hour, minute, second) = (number(time.next()?, 2)?, number(time.next()?, 2)?, number(time.next()?, 2)?);
    if date.next().is_some() || time.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    // A civil date to days, after Howard Hinnant's `days_from_civil`.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let seconds = (era * 146_097 + day_of_era - 719_468) * 86_400 + hour * 3600 + minute * 60 + second;
    // A date that is none, such as the 31st of a month with 30 days, reads as another.
    (time_written(seconds) == text).then_some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::fake::FakeMailer;
    use crate::ops::accounts::Nothing;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::comments::{
        add_comment, delete_comment, list_comments, list_waiting_threads, resolve_thread, CommentOfPage, CommentsOfPage, NamedAuthor,
        NewComment, Thread, ThreadOfPage,
    };
    use crate::ops::content::{replace_page, NewContent};
    use crate::ops::export::{export, ToExport};
    use crate::ops::import::record::{undo_import, ImportToUndo};
    use crate::ops::import::{import, Imported, ToImport, ZipGiven};
    use crate::ops::permissions::{Holder, Role};
    use crate::ops::testing::{fresh, fresh_with_mail, give_role, member};
    use crate::ops::tree::{create_page, get_tree, Entry, NewEntry, NewPage, TreeOfArea};
    use crate::ops::versions::Author;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;
    use std::collections::BTreeMap;
    use std::io::{Read, Write};

    fn area(core: &Core, admin: &Principal, name: &str) -> String {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output.id
    }

    fn page(core: &Core, writer: &Principal, area_id: &str, parent: Option<&str>, title: &str, markdown: &str) -> String {
        let entry = NewEntry { area_id: area_id.into(), parent_id: parent.map(Into::into), title: title.into() };
        create_page(core, writer, NewPage::with_markdown(entry, (!markdown.is_empty()).then(|| markdown.to_string()))).unwrap().output.id
    }

    fn comment(core: &Core, by: &Principal, page_id: &str, text: &str, thread_id: Option<&str>, quote: Option<&str>) -> Thread {
        let input = NewComment {
            page_id: page_id.into(),
            text: text.into(),
            thread_id: thread_id.map(Into::into),
            quote: quote.map(Into::into),
            ..NewComment::default()
        };
        add_comment(core, by, input).unwrap().output
    }

    fn exported(core: &Core, reader: &Principal, area_id: &str, comments: bool) -> String {
        export(core, reader, ToExport { area_id: area_id.into(), entry_id: None, comments, as_download: false }).unwrap().output.content.unwrap()
    }

    /// The files of a ZIP in base64, by path, each with its text; a directory with none.
    fn unzip(zip: &str) -> BTreeMap<String, String> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(BASE64.decode(zip).unwrap())).unwrap();
        let mut files = BTreeMap::new();
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            files.insert(file.name().unwrap().to_string(), text);
        }
        files
    }

    fn zip_of(files: &[(&str, &str)]) -> String {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (path, content) in files {
            zip.start_file(*path, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        BASE64.encode(zip.finish().unwrap().into_inner())
    }

    fn import_zip(core: &Core, writer: &Principal, area_id: &str, zip: String) -> Imported {
        import(core, writer, ToImport { area_id: area_id.into(), parent_id: None, zip: ZipGiven::sent(zip) }).unwrap().output
    }

    fn threads(core: &Core, reader: &Principal, page_id: &str) -> Vec<Thread> {
        list_comments(core, reader, CommentsOfPage { page_id: page_id.into(), include_resolved: true }).unwrap().output.threads
    }

    /// The Page at the top of the Area with this title.
    fn titled(core: &Core, reader: &Principal, area_id: &str, title: &str) -> Entry {
        let tree = get_tree(core, reader, TreeOfArea { area_id: area_id.into() }).unwrap().output.entries;
        tree.into_iter().find(|entry| entry.title == title).unwrap()
    }

    /// Engineering as Grace, its Admin, set it up: the Page Deploy with a
    /// Thread on a passage, resolved, and one about the whole Page with a
    /// reply by Ken's Agent, and beneath it the Page Hosts with a Thread
    /// whose first Comment is deleted.
    struct Engineering {
        grace: Principal,
        ken: Principal,
        area_id: String,
        deploy: String,
        hosts: String,
    }

    fn engineering(core: &crate::ops::testing::TestCore) -> Engineering {
        let grace = member(core, "Grace", false);
        let ken = member(core, "Ken", false);
        let area_id = area(core, &grace, "Engineering");
        give_role(core, &area_id, &ken, Role::Read);
        let deploy = page(core, &grace, &area_id, None, "Deploy", "Run the *rollback* script, then check the hosts.");
        let hosts = page(core, &grace, &area_id, Some(&deploy), "Hosts", "");
        let on_passage = comment(core, &ken, &deploy, "Which script?", None, Some("rollback script"));
        core.advance(60);
        resolve_thread(core, &grace, ThreadOfPage { page_id: deploy.clone(), thread_id: on_passage.id }).unwrap();
        core.advance(60);
        let asked = comment(core, &grace, &deploy, &format!("[@Ken](turtle:member/member-ken), see [x](turtle:{hosts})."), None, None);
        core.advance(60);
        let claude = Principal::Member {
            id: "member-ken".into(),
            workspace_admin: false,
            session: None,
            token: Some(crate::ops::TokenLimits { id: "token-claude".into(), read_only: false, areas: None }),
        };
        core.db()
            .execute(
                "INSERT INTO tokens (id, member_id, name, secret_digest, read_only, all_areas, created_at)
                 VALUES ('token-claude', 'member-ken', 'Claude', 'token-claude', 0, 1, 0)",
                [],
            )
            .unwrap();
        comment(core, &claude, &deploy, "Checked **all** of them.", Some(&asked.id), None);
        let gone = comment(core, &grace, &hosts, "Old.", None, None);
        comment(core, &ken, &hosts, "Still true.", Some(&gone.id), None);
        delete_comment(core, &grace, CommentOfPage { page_id: hosts.clone(), comment_id: gone.comments[0].id.clone() }).unwrap();
        Engineering { grace, ken, area_id, deploy, hosts }
    }

    #[test]
    fn an_export_holds_comments_only_when_asked_for_and_then_those_of_the_pages_the_exporter_can_read() {
        let core = fresh();
        let Engineering { grace, ken, area_id, hosts, .. } = engineering(&core);

        // Not asked for: as an Export was before there were Comments.
        let plain = unzip(&exported(&core, &grace, &area_id, false));
        assert_eq!(plain.keys().collect::<Vec<_>>(), ["Deploy.md", "Deploy/", "Deploy/Hosts.md"]);

        let files = unzip(&exported(&core, &grace, &area_id, true));
        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            ["Deploy.md", "Deploy/", "Deploy/Hosts.md", "Deploy/Hosts/", "Deploy/Hosts/_comments.json", "Deploy/_comments.json"]
        );
        // The Pages' own files are the same either way: no Markdown holds a Comment.
        assert_eq!((&files["Deploy.md"], &files["Deploy/Hosts.md"]), (&plain["Deploy.md"], &plain["Deploy/Hosts.md"]));
        assert_eq!(
            files["Deploy/_comments.json"],
            r#"{
  "format": 1,
  "threads": [
    {
      "resolved_at": "2023-11-14T22:14:20Z",
      "quote": "rollback script",
      "comments": [
        {
          "written_at": "2023-11-14T22:13:20Z",
          "author": {
            "kind": "member",
            "id": "member-ken",
            "name": "Ken"
          },
          "markdown": "Which script?"
        }
      ]
    },
    {
      "comments": [
        {
          "written_at": "2023-11-14T22:15:20Z",
          "author": {
            "kind": "member",
            "id": "member-grace",
            "name": "Grace"
          },
          "markdown": "[@Ken](turtle:member/member-ken), see [Hosts](<Hosts.md>)."
        },
        {
          "written_at": "2023-11-14T22:16:20Z",
          "author": {
            "kind": "agent_for_member",
            "name": "Claude",
            "member_id": "member-ken",
            "member_name": "Ken"
          },
          "markdown": "Checked **all** of them."
        }
      ]
    }
  ]
}
"#
        );
        let of_hosts: serde_json::Value = serde_json::from_str(&files["Deploy/Hosts/_comments.json"]).unwrap();
        assert_eq!(
            of_hosts["threads"][0]["comments"],
            serde_json::json!([
                {"written_at": "2023-11-14T22:16:20Z", "deleted": true},
                {"written_at": "2023-11-14T22:16:20Z", "author": {"kind": "member", "id": "member-ken", "name": "Ken"}, "markdown": "Still true."},
            ])
        );

        // Hosts gets Grants of its own, which leave Ken out: his Export has neither it nor its Comments.
        let db = core.db();
        crate::ops::permissions::set_own_grants(&db, &hosts, true).unwrap();
        crate::ops::permissions::grant(&db, &hosts, &Holder::Member("member-grace".into()), Role::Admin).unwrap();
        drop(db);
        let files = unzip(&exported(&core, &ken, &area_id, true));
        assert_eq!(files.keys().collect::<Vec<_>>(), ["Deploy.md", "Deploy/", "Deploy/_comments.json"]);
        assert!(files["Deploy/_comments.json"].contains(&format!("see [No access](turtle:{hosts}).")), "{}", files["Deploy/_comments.json"]);
    }

    #[test]
    fn an_export_with_comments_imported_into_the_same_turtle_has_them_again_by_the_same_people() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let Engineering { grace, ken, area_id, deploy, .. } = engineering(&core);
        let before = (mailer.sent().len(), list_waiting_threads(&core, &ken, Nothing {}).unwrap().output.threads.len());
        let copy = area(&core, &grace, "Copy");
        give_role(&core, &copy, &ken, Role::Read);

        let imported = import_zip(&core, &grace, &copy, exported(&core, &grace, &area_id, true));

        assert!(imported.problems.is_empty(), "{:?}", imported.problems);
        let (new_deploy, new_hosts) = (&imported.entries[0], &imported.entries[0].children[0]);
        assert_ne!(new_deploy.id, deploy, "the IDs are taken, so the copy has its own");
        let (original, copied) = (threads(&core, &ken, &deploy), threads(&core, &ken, &new_deploy.id));
        assert_eq!(copied.len(), 2);
        for (original, copied) in original.iter().zip(&copied) {
            assert_eq!(copied.resolved_at, original.resolved_at);
            assert_eq!(copied.passage.as_ref().map(|passage| (&passage.quote, passage.in_page)), original.passage.as_ref().map(|passage| (&passage.quote, passage.in_page)));
            for (original, copied) in original.comments.iter().zip(&copied.comments) {
                assert_eq!((&copied.author, copied.written_at, &copied.named_author), (&original.author, original.written_at, &None));
                assert_eq!((copied.may_delete, copied.deleted), (original.may_delete, original.deleted));
            }
        }
        assert_eq!(copied[0].passage.as_ref().map(|passage| (passage.quote.as_str(), passage.in_page)), Some(("rollback script", true)));
        assert_eq!(copied[0].comments[0].author, Some(Author::Member { id: "member-ken".into(), name: "Ken".into() }));
        // A link to a Page of the Export leads to the Page the import created.
        assert_eq!(
            copied[1].comments[0].markdown,
            format!("[@Ken](turtle:member/member-ken), see [Hosts](turtle:{}).\n", new_hosts.id)
        );
        assert_eq!(
            copied[1].comments[1].author,
            Some(Author::AgentForMember { name: "Claude".into(), member_id: "member-ken".into(), member_name: "Ken".into() })
        );
        // That link counts as a Backlink of the imported Page, as one in a Comment written here does.
        core.save_changed_pages().unwrap();
        core.catch_up_search().unwrap();
        let linking = crate::ops::links::list_backlinks(&core, &ken, crate::ops::links::BacklinksOfPage { page_id: new_hosts.id.clone() }).unwrap().output;
        assert_eq!(linking.pages.iter().map(|page| (page.id.as_str(), page.only_in_comments)).collect::<Vec<_>>(), [(new_deploy.id.as_str(), true)]);
        let of_hosts = threads(&core, &ken, &new_hosts.id);
        assert_eq!(of_hosts[0].comments.iter().map(|comment| comment.deleted).collect::<Vec<_>>(), [true, false]);

        // The import mails nobody and makes no Thread wait for anyone, though a Comment mentions Ken and Grace wrote after him.
        let waiting = |person: &Principal| list_waiting_threads(&core, person, Nothing {}).unwrap().output.threads.len();
        assert_eq!((mailer.sent().len(), waiting(&ken)), before);
        // A reply written now is like any other: it waits for whoever wrote in the Thread before.
        comment(&core, &grace, &new_deploy.id, "Thanks.", Some(&copied[1].id), None);
        assert_eq!((mailer.sent().len(), waiting(&ken)), (before.0 + 1, before.1 + 1));

        // Undoing the import takes the Comments along with the Pages.
        undo_import(&core, &grace, ImportToUndo { import_id: imported.import_id }).unwrap();
        let gone = list_comments(&core, &grace, CommentsOfPage { page_id: new_deploy.id.clone(), include_resolved: true }).unwrap_err();
        assert_eq!(gone.kind(), "not_found");
        assert_eq!(waiting(&ken), before.1);
    }

    #[test]
    fn only_an_admin_of_the_area_imports_comments_as_their_authors_accounts_and_each_points_at_its_import() {
        let core = fresh();
        let Engineering { grace, ken, area_id, .. } = engineering(&core);
        let zip = exported(&core, &grace, &area_id, true);
        let copy = area(&core, &grace, "Copy");
        give_role(&core, &copy, &ken, Role::Write);

        // Ken may write in Copy, which does not let him say what Grace wrote, nor what he wrote himself.
        let by_ken = import_zip(&core, &ken, &copy, zip.clone());
        let named: Vec<_> = threads(&core, &ken, &by_ken.entries[0].id)
            .iter()
            .flat_map(|thread| &thread.comments)
            .map(|comment| (comment.author.clone(), comment.named_author.clone(), comment.may_delete))
            .collect();
        assert_eq!(
            named,
            [
                (None, Some(NamedAuthor::Member { name: "Ken".into() }), false),
                (None, Some(NamedAuthor::Member { name: "Grace".into() }), false),
                (None, Some(NamedAuthor::AgentForMember { name: "Claude".into(), member_name: "Ken".into() }), false),
            ]
        );
        // Grace is Admin of Copy: the same file gives the Comments to the accounts.
        let by_grace = import_zip(&core, &grace, &copy, zip);
        let first = &threads(&core, &ken, &by_grace.entries[0].id)[0].comments[0];
        assert_eq!((&first.author, &first.named_author), (&Some(Author::Member { id: "member-ken".into(), name: "Ken".into() }), &None));

        // Each imported Comment points at the import that wrote it, which says who brought it in and when.
        let db = core.db();
        for imported in [&by_ken, &by_grace] {
            let (comments, of_this_import): (i64, i64) = db
                .query_row(
                    "SELECT count(*), count(CASE WHEN comments.import_id = ?2 THEN 1 END)
                     FROM comments JOIN comment_threads ON comment_threads.id = comments.thread_id
                     WHERE comment_threads.page_id IN (?1, ?3)",
                    rusqlite::params![imported.entries[0].id, imported.import_id, imported.entries[0].children[0].id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert_eq!((comments, of_this_import), (5, 5));
        }
    }

    #[test]
    fn an_edited_comment_says_when_it_was_edited_in_the_export_and_after_the_import() {
        use crate::ops::comments::{edit_comment, EditedComment};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let deploy = page(&core, &grace, &area_id, None, "Deploy", "Check the hosts.");
        let started = comment(&core, &grace, &deploy, "Chekc all of them?", None, None);
        comment(&core, &grace, &deploy, "Yes.", Some(&started.id), None);
        core.advance(90);
        let edit = EditedComment { page_id: deploy.clone(), comment_id: started.comments[0].id.clone(), text: "Check all of them?".into() };
        edit_comment(&core, &grace, edit).unwrap();

        let zip = exported(&core, &grace, &area_id, true);
        let file: serde_json::Value = serde_json::from_str(&unzip(&zip)["Deploy/_comments.json"]).unwrap();
        assert_eq!(
            file["threads"][0]["comments"],
            serde_json::json!([
                {
                    "written_at": "2023-11-14T22:13:20Z",
                    "edited_at": "2023-11-14T22:14:50Z",
                    "author": {"kind": "member", "id": "member-grace", "name": "Grace"},
                    "markdown": "Check all of them?",
                },
                {"written_at": "2023-11-14T22:13:20Z", "author": {"kind": "member", "id": "member-grace", "name": "Grace"}, "markdown": "Yes."},
            ])
        );

        let copy = area(&core, &grace, "Copy");
        let imported = import_zip(&core, &grace, &copy, zip);
        let comments = threads(&core, &grace, &imported.entries[0].id).remove(0).comments;
        let original = threads(&core, &grace, &deploy).remove(0).comments;
        assert_eq!(
            comments.iter().map(|comment| comment.edited_at).collect::<Vec<_>>(),
            original.iter().map(|comment| comment.edited_at).collect::<Vec<_>>()
        );
        assert_eq!(comments[0].edited_at, Some(comments[0].written_at + 90));
    }

    #[test]
    fn in_an_empty_turtle_imported_comments_keep_their_authors_names_and_belong_to_nobody() {
        let core = fresh();
        let Engineering { grace, area_id, deploy, hosts, .. } = engineering(&core);
        let zip = exported(&core, &grace, &area_id, true);

        // Another Turtle, later.
        let elsewhere = fresh();
        elsewhere.advance(3600);
        let ada = member(&elsewhere, "Ada", false);
        let lin = member(&elsewhere, "Lin", false);
        let copy = area(&elsewhere, &ada, "Copy");
        give_role(&elsewhere, &copy, &lin, Role::Write);
        let imported = import_zip(&elsewhere, &lin, &copy, zip);

        assert!(imported.problems.is_empty(), "{:?}", imported.problems);
        // Nothing has these IDs here, so the Pages keep them.
        assert_eq!((&imported.entries[0].id, &imported.entries[0].children[0].id), (&deploy, &hosts));
        let copied = threads(&elsewhere, &ada, &deploy);
        assert_eq!(copied.len(), 2);
        assert!(copied[0].resolved_at.is_some());
        assert_eq!(copied[0].passage.as_ref().map(|passage| (passage.quote.as_str(), passage.in_page)), Some(("rollback script", true)));
        let authors: Vec<_> = copied.iter().flat_map(|thread| &thread.comments).map(|comment| (&comment.author, comment.named_author.clone())).collect();
        assert_eq!(
            authors,
            [
                (&None, Some(NamedAuthor::Member { name: "Ken".into() })),
                (&None, Some(NamedAuthor::Member { name: "Grace".into() })),
                (&None, Some(NamedAuthor::AgentForMember { name: "Claude".into(), member_name: "Ken".into() })),
            ]
        );
        // A Mention of someone who is not here names nobody, as in content.
        assert_eq!(copied[1].comments[0].markdown, format!("[@](turtle:member/member-ken), see [Hosts](turtle:{hosts}).\n"));
        // Nobody is the author, not even who imported them: an Admin of the Page may delete them.
        let may_delete = |reader: &Principal| threads(&elsewhere, reader, &deploy).iter().flat_map(|thread| &thread.comments).all(|comment| comment.may_delete);
        assert!(may_delete(&ada));
        assert!(threads(&elsewhere, &lin, &deploy).iter().flat_map(|thread| &thread.comments).all(|comment| !comment.may_delete));
        // Whoever can read the Page replies as to any Thread.
        let replied = comment(&elsewhere, &lin, &deploy, "Noted.", Some(&copied[1].id), None);
        assert_eq!(replied.comments.len(), 3);

        // Exported again, the names are still there, now without an ID.
        let again = unzip(&exported(&elsewhere, &ada, &copy, true));
        let file: serde_json::Value = serde_json::from_str(&again["Deploy/_comments.json"]).unwrap();
        assert_eq!(file["threads"][0]["comments"][0]["author"], serde_json::json!({"kind": "member", "name": "Ken"}));
        assert_eq!(
            file["threads"][1]["comments"][1]["author"],
            serde_json::json!({"kind": "agent_for_member", "name": "Claude", "member_name": "Ken"})
        );
    }

    #[test]
    fn an_imported_passage_is_found_where_its_text_stands_once_and_is_otherwise_no_longer_in_the_page() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let thread = |quote: &str| format!(r#"{{"quote": "{quote}", "comments": [{{"written_at": "2026-12-04T12:13:14Z", "markdown": "Why?"}}]}}"#);
        let comments = format!(r#"{{"format": 1, "threads": [{}, {}, {}, {}]}}"#, thread("the hosts"), thread("check"), thread("the firewall"), thread("check the hosts"));
        let files = [("Deploy.md", "First check the **hosts**.\n\nThen check the logs.\n"), ("Deploy/_comments.json", comments.as_str())];

        let imported = import_zip(&core, &grace, &area_id, zip_of(&files));

        assert!(imported.problems.is_empty(), "{:?}", imported.problems);
        let page_id = &imported.entries[0].id;
        let passages: Vec<(String, bool)> = threads(&core, &grace, page_id).into_iter().map(|thread| thread.passage.map(|passage| (passage.quote, passage.in_page)).unwrap()).collect();
        assert_eq!(
            passages,
            [("the hosts".to_string(), true), ("check".to_string(), false), ("the firewall".to_string(), false), ("check the hosts".to_string(), true)],
            "once, more than once, not at all, and once across formatting"
        );
        // Where it stands, it keeps to its text while the Page is edited.
        replace_page(&core, &grace, NewContent { page_id: page_id.clone(), markdown: "First check all the hosts again.\n".into() }).unwrap();
        let found = threads(&core, &grace, page_id).remove(0).passage.unwrap();
        assert_eq!((found.quote.as_str(), found.in_page), ("the hosts", true));
        // An author the file does not name is nobody.
        let first = &threads(&core, &grace, page_id)[0].comments[0];
        assert_eq!((&first.author, &first.named_author, first.written_at), (&None, &None, 1_796_386_394));
    }

    #[test]
    fn what_is_wrong_with_a_file_of_comments_is_told_and_the_rest_comes_in() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let threads_of_deploy = r##"{"format": 1, "threads": [
            {"comments": [{"written_at": "2026-12-04T12:13:14Z", "markdown": "Fine."}]},
            {"comments": [{"written_at": "last Friday", "markdown": "When?"}]},
            {"comments": [{"written_at": "2026-12-04T12:13:14Z", "markdown": "# A heading"}]},
            {"comments": [{"written_at": "2026-12-04T12:13:14Z", "deleted": true}]}
        ]}"##;
        let files = [
            ("Deploy.md", "Check the hosts.\n"),
            ("Deploy/_comments.json", threads_of_deploy),
            ("Hosts.md", "All of them.\n"),
            ("Hosts/_comments.json", "not JSON"),
            ("Later.md", ""),
            ("Later/_comments.json", r#"{"format": 2, "threads": [], "more": true}"#),
            // In no Page's directory: a file like any other.
            ("_comments.json", r#"{"format": 1, "threads": []}"#),
        ];

        let imported = import_zip(&core, &grace, &area_id, zip_of(&files));

        let told: Vec<(&str, &str)> = imported.problems.iter().map(|problem| (problem.file.as_str(), problem.message.as_str())).collect();
        assert_eq!(
            told,
            [
                ("Deploy/_comments.json", "A Thread in it was left out: \u{201c}last Friday\u{201d} is not a time such as 2026-12-04T12:13:14Z."),
                ("Hosts/_comments.json", "It is not a file of Comments as Turtle exports them, so the Comments of its Page were left out."),
                (
                    "Later/_comments.json",
                    "It was written by a newer Turtle than this one, so the Comments of its Page were left out. Update Turtle and import again."
                ),
                (
                    "Deploy/_comments.json",
                    "A Thread in it was left out: A Comment holds running text in paragraphs, with links and Mentions. Leave out headings, lists, quotes, tables, code blocks, images and Attachments."
                ),
                ("_comments.json", "It is not Markdown, no Page links to it and it is in no Page's _attachments directory, so it was left out."),
            ]
        );
        let deploy = titled(&core, &grace, &area_id, "Deploy");
        let kept = threads(&core, &grace, &deploy.id);
        assert_eq!(kept.iter().map(|thread| thread.comments[0].markdown.as_str()).collect::<Vec<_>>(), ["Fine.\n"]);
        assert!(threads(&core, &grace, &titled(&core, &grace, &area_id, "Hosts").id).is_empty());
        assert!(threads(&core, &grace, &titled(&core, &grace, &area_id, "Later").id).is_empty());
    }

    #[test]
    fn an_imported_comment_deleted_while_replies_follow_it_keeps_no_name() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let comments = r#"{"format": 1, "threads": [{"comments": [
            {"written_at": "2026-12-04T12:13:14Z", "author": {"kind": "member", "id": "member-ken", "name": "Ken"}, "markdown": "Old."},
            {"written_at": "2026-12-04T12:14:14Z", "author": {"kind": "agent", "name": "Robot"}, "markdown": "Still true."}
        ]}]}"#;
        let imported = import_zip(&core, &grace, &area_id, zip_of(&[("Deploy.md", "Check the hosts.\n"), ("Deploy/_comments.json", comments)]));
        let page_id = &imported.entries[0].id;
        let first = threads(&core, &grace, page_id)[0].comments[0].id.clone();

        delete_comment(&core, &grace, CommentOfPage { page_id: page_id.clone(), comment_id: first }).unwrap();

        let files = unzip(&exported(&core, &grace, &area_id, true));
        let file: serde_json::Value = serde_json::from_str(&files["Deploy/_comments.json"]).unwrap();
        assert_eq!(file["threads"][0]["comments"][0], serde_json::json!({"written_at": "2026-12-04T12:13:14Z", "deleted": true}));
        assert_eq!(file["threads"][0]["comments"][1]["author"], serde_json::json!({"kind": "agent", "name": "Robot"}));
    }

    #[test]
    fn an_imported_thread_keeps_the_order_of_its_file_though_a_reply_is_dated_earlier() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let comments = r#"{"format": 1, "threads": [{"comments": [
            {"written_at": "2026-06-01T00:00:00Z", "markdown": "First."},
            {"written_at": "2026-01-01T00:00:00Z", "markdown": "Reply."}
        ]}]}"#;

        let imported = import_zip(&core, &grace, &area_id, zip_of(&[("Deploy.md", "Check the hosts.\n"), ("Deploy/_comments.json", comments)]));

        let thread = threads(&core, &grace, &imported.entries[0].id).remove(0);
        let read: Vec<(&str, i64)> = thread.comments.iter().map(|comment| (comment.markdown.as_str(), comment.written_at)).collect();
        // The reply is dated no earlier than what it answers.
        assert_eq!(read, [("First.\n", 1_780_272_000), ("Reply.\n", 1_780_272_000)]);
    }

    #[test]
    fn an_imported_author_without_an_account_or_a_name_is_nobody() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let comment = |author: &str| format!(r#"{{"comments": [{{"written_at": "2026-12-04T12:13:14Z", "author": {author}, "markdown": "Hi."}}]}}"#);
        let comments = format!(
            r#"{{"format": 1, "threads": [{}, {}, {}]}}"#,
            comment(r#"{"kind": "agent", "name": " "}"#),
            comment(r#"{"kind": "agent_for_member", "name": "Claude", "member_name": ""}"#),
            comment(r#"{"kind": "member", "name": ""}"#),
        );

        let imported = import_zip(&core, &grace, &area_id, zip_of(&[("Deploy.md", "Check the hosts.\n"), ("Deploy/_comments.json", &comments)]));

        let authors: Vec<_> = threads(&core, &grace, &imported.entries[0].id).iter().map(|thread| (thread.comments[0].author.clone(), thread.comments[0].named_author.clone())).collect();
        assert_eq!(authors, [(None, None), (None, None), (None, None)]);
    }

    #[test]
    fn a_time_is_written_in_utc_and_read_back_and_anything_else_is_no_time() {
        assert_eq!(time_written(0), "1970-01-01T00:00:00Z");
        assert_eq!(time_written(1_796_386_394), "2026-12-04T12:13:14Z");
        assert_eq!(time_written(951_782_400), "2000-02-29T00:00:00Z");
        for seconds in [0, 1_796_386_394, 951_782_400, 4_102_444_799] {
            assert_eq!(time_read(&time_written(seconds)), Some(seconds));
        }
        for text in ["", "2026-12-04", "2026-12-04T12:13:14", "2026-12-04T12:13:14+01:00", "2026-02-30T00:00:00Z", "2026-13-01T00:00:00Z", "yesterday"] {
            assert_eq!(time_read(text), None, "{text}");
        }
    }
}
