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
    author: Option<FileAuthor>,
    deleted: bool,
    pub content: Vec<Block>,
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
        read.push(IncomingComment {
            written_at: time(&comment.written_at)?,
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
/// mailed and no Thread waits for anyone. An account here with the ID a
/// Comment's author had is its author; otherwise the Comment keeps the name
/// and belongs to nobody. A passage is found by its text where that stands
/// exactly once in the Page; otherwise the Thread keeps the text it quoted,
/// no longer in the Page.
pub(in crate::ops) fn write(core: &Core, page_id: &str, threads: Vec<IncomingThread>) -> Result<Vec<String>, OpError> {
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
    let passages: Vec<Option<(String, Vec<u8>, Vec<u8>)>> = if quoted {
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
            // Who it is by: an account here, or else the name alone.
            let (mut member_id, mut agent_id, mut agent, mut author_name) = (None, None, String::new(), None);
            match comment.author {
                Some(FileAuthor::Member { id, name }) => match id {
                    Some(id) if exists("members", &id)? => member_id = Some(id),
                    _ => author_name = Some(name),
                },
                Some(FileAuthor::AgentForMember { name, member_id: id, member_name }) => {
                    agent = name;
                    match id {
                        Some(id) if exists("members", &id)? => member_id = Some(id),
                        _ => author_name = Some(member_name),
                    }
                }
                Some(FileAuthor::Agent { id, name }) => match id {
                    Some(id) if exists("agents", &id)? => agent_id = Some(id),
                    _ => {
                        agent = name;
                        author_name = Some(String::new());
                    }
                },
                None => {}
            }
            transaction.execute(
                "INSERT INTO comments (id, thread_id, markdown, written_at, member_id, agent_id, agent, author_name, deleted_at, imported)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1)",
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
                ],
            )?;
        }
    }
    transaction.commit()?;
    Ok(problems)
}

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
