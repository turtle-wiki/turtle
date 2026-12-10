//! Comments on a Page, at its end: Threads of a Comment and its replies, one
//! level deep, which can be resolved and reopened. A Comment is not content
//! (ADR-0006): no Version, Markdown or Share Link holds it, an Export only
//! when asked to (`comment_file`), and nobody reading without an account
//! sees it. A Mention in a Comment reaches
//! the person: by mail when Turtle sends mail, and on their start screen.
//!
//! A Thread may be about a passage of the Page (`crate::passage`): kept
//! beside it as two positions that move with the Page's text, with the text
//! it held then. Nothing of it is written into the Page, so someone who can
//! only read the Page can comment on a passage. The open Page follows its
//! passages through every change (`live::Pages::passages`), so one whose
//! paragraph is split or joined, which loses its positions, keeps its place.

use super::accounts::{self, InterfaceLanguage, Nothing};
use super::links::NO_ACCESS;
use super::permissions::{self, Role};
use super::tree::{self, Kind};
use super::versions::{stored_author, Author};
use super::{areas, members, profiles, tokens};
use super::{may_change, Catalogue, Core, OpError, OpResult, Principal};
use crate::i18n;
use crate::mail::Mail;
use crate::markdown::Linked;
use crate::model::{Block, Inline};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue
        .add(
            "list_comments",
            "Lists the Comments on a Page in their Threads, the oldest Thread first, each Comment after the one it follows. A Thread about a passage gives the text it quoted and whether that passage is still in the Page. Resolved Threads are left out unless asked for; how many there are is told either way. Needs the Read Role.",
            list_comments,
        )
        .changes = false;
    catalogue.add(
        "add_comment",
        "Writes a Comment on a Page: one that starts a Thread, or a reply to a Thread. A Thread can be about a passage of the Page, given by quoting it exactly as it reads; the passage is not changed. A reply to a resolved Thread reopens it. Each person the Comment mentions and, for a reply, each person who wrote earlier in the Thread is told by mail when Turtle sends mail, and finds the Thread on their start screen. Needs the Read Role.",
        add_comment,
    );
    catalogue.add(
        "resolve_thread",
        "Resolves a Thread of a Page once what it raised is settled; it stays, out of the way. Whoever started it can, and anyone with the Write Role on the Page.",
        resolve_thread,
    );
    catalogue.add(
        "reopen_thread",
        "Reopens a resolved Thread of a Page. Whoever started it can, and anyone with the Write Role on the Page.",
        reopen_thread,
    );
    catalogue.add(
        "delete_comment",
        "Deletes a Comment. Its author can, and anyone with the Admin Role on the Page. A Comment that replies follow leaves a line saying it was deleted, so they keep their place; a Thread with nothing left is gone.",
        delete_comment,
    );
    catalogue.add(
        "edit_comment",
        "Changes the text of a Comment. Only its author can. The Comment keeps its place and when it was written, and shows that it was edited; its earlier text is not kept. A resolved Thread stays resolved. A person the Comment mentions only now is mailed as for a new Comment when Turtle sends mail, and finds the Thread on their start screen unless it is resolved or they wrote in it after the Comment; nobody else is told again, and a Thread no longer waits for someone whose Mention is gone.",
        edit_comment,
    );
    catalogue
        .add(
            "list_waiting_threads",
            "Lists the open Threads that wait for the caller, the one most recently written in first: those where a Comment mentions them, and those where someone wrote after them. A Thread about a passage gives the text it quoted, a long one in part. A Thread leaves the list once it is resolved or the caller replies. Only on Pages the caller can read.",
            list_waiting_threads,
        )
        .changes = false;
}

/// The longest Comment, generous for a few paragraphs.
const MAX_COMMENT_LENGTH: usize = 10_000;
/// How much of a passage a mail and the start screen show.
const MAX_SHOWN_QUOTE_LENGTH: usize = 200;

/// The longest passage a Thread can be about.
pub(super) const MAX_QUOTE_LENGTH: usize = 10_000;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CommentsOfPage {
    pub page_id: String,
    /// Whether to list the resolved Threads too. False when left out.
    #[serde(default)]
    pub include_resolved: bool,
}

/// The Comments on a Page.
#[derive(Debug, Serialize, JsonSchema)]
pub struct PageComments {
    /// The oldest first.
    pub threads: Vec<Thread>,
    /// How many resolved Threads were left out.
    pub resolved_left_out: u32,
}

/// A Comment and the replies to it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Thread {
    pub id: String,
    /// When it was resolved, in seconds since the Unix epoch; none while it is open.
    pub resolved_at: Option<i64>,
    /// Whether the caller may resolve and reopen it.
    pub may_resolve: bool,
    /// The passage of the Page it is about; none for a Thread about the whole Page.
    pub passage: Option<Passage>,
    /// The Comment that started it first, then the replies in the order they were written.
    pub comments: Vec<Comment>,
}

/// The passage of a Page a Thread is about. It is not content: the Page
/// holds no trace of it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Passage {
    /// The text it held when the Thread was started.
    pub quote: String,
    /// Whether any of its text is still in the Page. Once it is deleted, the
    /// Thread stays, about the text it quoted.
    pub in_page: bool,
    /// Where it is, for the editor to show it: where it starts and ends in
    /// the Page's collaborative document.
    pub anchor: Anchor,
}

/// Where a passage is in a Page's collaborative document: two Yjs relative
/// positions, each encoded as Yjs encodes them and then in Base64. The
/// editor makes and reads them; an Agent quotes the passage instead.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Anchor {
    /// Sticks to the passage's first character.
    pub start: String,
    /// Sticks to the passage's last character.
    pub end: String,
}

/// One Comment, as the caller is shown it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Comment {
    pub id: String,
    /// Seconds since the Unix epoch.
    pub written_at: i64,
    /// Who wrote it: a Member or Guest, an Agent acting for one, or a
    /// standalone Agent. None once it is deleted or its author was removed.
    pub author: Option<Author>,
    /// Deleted while replies follow it: it has neither text nor author.
    pub deleted: bool,
    /// The text as Markdown, each Page link with the title the caller may
    /// see and each Mention with the person's current name.
    pub markdown: String,
    /// The same text in paragraphs of pieces, for showing it.
    pub paragraphs: Vec<Vec<Piece>>,
    /// Whether the caller may delete it.
    pub may_delete: bool,
    /// When its author last changed its text, in seconds since the Unix
    /// epoch; none for a Comment that reads as it was written.
    pub edited_at: Option<i64>,
    /// Whether the caller may edit it: only its author may.
    pub may_edit: bool,
    /// Who wrote it, by name only, for a Comment an import brought in whose
    /// author has no account here: it belongs to nobody. None otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named_author: Option<NamedAuthor>,
}

/// Who wrote a Comment that an import brought in, as the Export named them,
/// where no account here is that author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NamedAuthor {
    /// A Member or Guest.
    Member { name: String },
    /// An Agent acting for a person.
    AgentForMember { name: String, member_name: String },
    /// A standalone Agent.
    Agent { name: String },
}

/// A piece of a Comment's running text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Piece {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        strike: bool,
        code: bool,
        /// The address it links to, if any.
        link: Option<String>,
    },
    /// A link to a Page, with its title; none for a Page the caller may not read.
    PageLink { page_id: String, title: Option<String> },
    /// A Mention, with the person's current name; none for an ID that names nobody.
    Mention { person_id: String, name: Option<String> },
    /// A line break within the paragraph.
    Break,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct NewComment {
    pub page_id: String,
    /// Running text as Markdown, in paragraphs: bold, italic, code, links,
    /// Page links (`[title](turtle:<Page ID>)`) and Mentions
    /// (`[@Name](turtle:member/<ID>)`). No headings, lists, quotes, tables,
    /// code blocks, images or Attachments. At most 10000 characters.
    pub text: String,
    /// The Thread it replies to; it starts a Thread of its own when left out.
    #[serde(default)]
    pub thread_id: Option<String>,
    /// For a Comment that starts a Thread about a passage of the Page: the
    /// passage, exactly as it reads, without Markdown formatting, such as
    /// "rollback step" for `the **rollback** step`. Spaces and line breaks,
    /// also between paragraphs, may be any whitespace. A Mention, a Page link
    /// or a Status inside the passage is not part of it: quote the text
    /// before or after one. It has to occur once
    /// in the Page, or once in the Section given.
    #[serde(default)]
    pub quote: Option<String>,
    /// The heading of the Section the quote is in, without the leading `#`s,
    /// as `replace_section` takes it. Needed only when the quote occurs more
    /// than once in the Page.
    #[serde(default)]
    pub section: Option<String>,
    /// Which of the Sections with that heading, counting from 1 at the top
    /// of the Page. Needed only when several Sections have it.
    #[serde(default)]
    pub section_occurrence: Option<u32>,
    /// Where the quoted passage is, as the editor sends it beside the quote.
    /// Agents leave it out.
    #[serde(default)]
    pub anchor: Option<Anchor>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ThreadOfPage {
    pub page_id: String,
    pub thread_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CommentOfPage {
    pub page_id: String,
    pub comment_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EditedComment {
    pub page_id: String,
    pub comment_id: String,
    /// The text the Comment holds from now on, in place of all it held:
    /// running text as Markdown, as `add_comment` takes it. At most 10000
    /// characters.
    pub text: String,
}

/// The Threads that wait for the caller.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WaitingThreads {
    /// The one most recently written in first.
    pub threads: Vec<WaitingThread>,
}

/// A Thread that waits for the caller, with the newest Comment that does.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WaitingThread {
    pub page_id: String,
    pub page_title: String,
    pub thread_id: String,
    /// The passage of the Page the Thread is about, on one line: all of a
    /// short one, the first 200 characters or so of a longer one, ending
    /// in `…`. None for a Thread about the whole Page. It is the text the
    /// Thread quoted when it started, whether or not the Page still says it.
    pub quote: Option<String>,
    /// The newest Comment written after the caller's last, or mentioning them.
    pub comment: Comment,
}

pub fn list_comments(core: &Core, principal: &Principal, input: CommentsOfPage) -> OpResult<PageComments> {
    areas::signed_in(principal)?;
    readable_page(&core.db(), principal, &input.page_id)?;
    let passages = passages_of(core, &input.page_id)?;
    let db = core.db();
    let role = readable_page(&db, principal, &input.page_id)?.role;
    let mut threads = Vec::new();
    let mut resolved_left_out = 0;
    for (thread_id, resolved_at) in threads_of(&db, &input.page_id)? {
        if resolved_at.is_some() && !input.include_resolved {
            resolved_left_out += 1;
            continue;
        }
        threads.push(thread(&db, principal, role, &thread_id, resolved_at, &passages)?);
    }
    Ok(PageComments { threads, resolved_left_out }.into())
}

pub fn add_comment(core: &Core, principal: &Principal, input: NewComment) -> OpResult<Thread> {
    may_change(principal)?;
    // Refuses nobody signed in before anything is looked up.
    let author = tokens::author_of(core, principal)?;
    readable_page(&core.db(), principal, &input.page_id)?;
    // The Page is checked before the text, so an unreadable one stays hidden
    // whatever is sent.
    let blocks = valid_text(&input.text)?;
    let passage = passage_of(core, principal, &input)?;
    let db = core.db();
    let now = core.now();
    let transaction = db.unchecked_transaction()?;
    // Checked again where the Comment is written: the Page may have gone out
    // of reach while the passage was looked for.
    let role = readable_page(&transaction, principal, &input.page_id)?.role;
    let thread_id = match &input.thread_id {
        Some(thread_id) => {
            thread_on_page(&transaction, &input.page_id, thread_id)?;
            // Replying to a resolved Thread raises it again.
            transaction.execute("UPDATE comment_threads SET resolved_at = NULL WHERE id = ?1", [thread_id])?;
            thread_id.clone()
        }
        None => {
            let thread_id = accounts::random_hex(16)?;
            let (quote, start, end) = match &passage {
                Some((quote, anchor)) => {
                    let (start, end) = anchor.encode();
                    (Some(quote.as_str()), Some(start), Some(end))
                }
                None => (None, None, None),
            };
            transaction.execute(
                "INSERT INTO comment_threads (id, page_id, started_at, quote, passage_start, passage_end)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![thread_id, input.page_id, now, quote, start, end],
            )?;
            thread_id
        }
    };
    let comment_id = accounts::random_hex(16)?;
    let (member_id, agent_id, agent) = author.stored();
    transaction.execute(
        "INSERT INTO comments (id, thread_id, markdown, written_at, member_id, agent_id, agent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![comment_id, thread_id, crate::markdown::to_markdown(&blocks), now, member_id, agent_id, agent],
    )?;
    for person_id in crate::model::mentioned_people(&blocks) {
        transaction.execute(
            "INSERT INTO comment_mentions (comment_id, person_id) VALUES (?1, ?2)",
            rusqlite::params![comment_id, person_id],
        )?;
    }
    transaction.commit()?;
    drop(db);
    let passages = passages_of(core, &input.page_id)?;
    let written = thread(&core.db(), principal, role, &thread_id, None, &passages)?;
    comments_changed(core, &input.page_id);
    tell_the_people_concerned(core, &input.page_id, &comment_id, Concerned::ByANewComment);
    Ok(written.into())
}

pub fn resolve_thread(core: &Core, principal: &Principal, input: ThreadOfPage) -> OpResult<Thread> {
    set_resolved(core, principal, input, true)
}

pub fn reopen_thread(core: &Core, principal: &Principal, input: ThreadOfPage) -> OpResult<Thread> {
    set_resolved(core, principal, input, false)
}

fn set_resolved(core: &Core, principal: &Principal, input: ThreadOfPage, resolved: bool) -> OpResult<Thread> {
    may_change(principal)?;
    areas::signed_in(principal)?;
    let db = core.db();
    let role = readable_page(&db, principal, &input.page_id)?.role;
    thread_on_page(&db, &input.page_id, &input.thread_id)?;
    if !may_resolve(&db, principal, role, &input.thread_id)? {
        return Err(OpError::NotPermitted(if resolved {
            "Only whoever started the Thread, or someone with the Write Role on the Page, can resolve it.".into()
        } else {
            "Only whoever started the Thread, or someone with the Write Role on the Page, can reopen it.".into()
        }));
    }
    let resolved_at = resolved.then(|| core.now());
    // Resolving a resolved Thread keeps when it was first resolved.
    db.execute(
        "UPDATE comment_threads SET resolved_at = CASE WHEN ?1 IS NULL THEN NULL ELSE coalesce(resolved_at, ?1) END
         WHERE id = ?2",
        rusqlite::params![resolved_at, input.thread_id],
    )?;
    let resolved_at: Option<i64> =
        db.query_row("SELECT resolved_at FROM comment_threads WHERE id = ?1", [&input.thread_id], |row| row.get(0))?;
    drop(db);
    let passages = passages_of(core, &input.page_id)?;
    let changed = thread(&core.db(), principal, role, &input.thread_id, resolved_at, &passages)?;
    comments_changed(core, &input.page_id);
    Ok(changed.into())
}

pub fn delete_comment(core: &Core, principal: &Principal, input: CommentOfPage) -> OpResult<()> {
    may_change(principal)?;
    areas::signed_in(principal)?;
    let db = core.db();
    let role = readable_page(&db, principal, &input.page_id)?.role;
    let found: Option<(String, Option<String>, Option<String>)> = db
        .query_row(
            "SELECT comments.thread_id, comments.member_id, comments.agent_id
             FROM comments JOIN comment_threads ON comment_threads.id = comments.thread_id
             WHERE comments.id = ?1 AND comment_threads.page_id = ?2 AND comments.deleted_at IS NULL",
            rusqlite::params![input.comment_id, input.page_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let (thread_id, member_id, agent_id) = found.ok_or_else(no_such_comment)?;
    if role < Role::Admin && !same_person(principal, member_id.as_deref(), agent_id.as_deref()) {
        return Err(OpError::NotPermitted(
            "Only whoever wrote the Comment, or an Admin of the Page, can delete it.".into(),
        ));
    }
    let transaction = db.unchecked_transaction()?;
    let first: String = transaction.query_row(
        "SELECT id FROM comments WHERE thread_id = ?1 ORDER BY written_at, rowid LIMIT 1",
        [&thread_id],
        |row| row.get(0),
    )?;
    let replies_follow: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM comments WHERE thread_id = ?1 AND id != ?2 AND deleted_at IS NULL)",
        rusqlite::params![thread_id, input.comment_id],
        |row| row.get(0),
    )?;
    if first == input.comment_id && replies_follow {
        // The replies keep their place under a line saying it was deleted.
        transaction.execute(
            "UPDATE comments SET markdown = '', member_id = NULL, agent_id = NULL, agent = '', author_name = NULL, deleted_at = ?1
             WHERE id = ?2",
            rusqlite::params![core.now(), input.comment_id],
        )?;
        transaction.execute("DELETE FROM comment_mentions WHERE comment_id = ?1", [&input.comment_id])?;
    } else {
        transaction.execute("DELETE FROM comments WHERE id = ?1", [&input.comment_id])?;
    }
    transaction.execute(
        "DELETE FROM comment_threads WHERE id = ?1
           AND NOT EXISTS (SELECT 1 FROM comments WHERE thread_id = ?1 AND deleted_at IS NULL)",
        [&thread_id],
    )?;
    transaction.commit()?;
    drop(db);
    comments_changed(core, &input.page_id);
    Ok(().into())
}

pub fn edit_comment(core: &Core, principal: &Principal, input: EditedComment) -> OpResult<Thread> {
    may_change(principal)?;
    areas::signed_in(principal)?;
    let db = core.db();
    let role = readable_page(&db, principal, &input.page_id)?.role;
    let found: Option<(String, Option<String>, Option<String>)> = db
        .query_row(
            "SELECT comments.thread_id, comments.member_id, comments.agent_id
             FROM comments JOIN comment_threads ON comment_threads.id = comments.thread_id
             WHERE comments.id = ?1 AND comment_threads.page_id = ?2 AND comments.deleted_at IS NULL",
            rusqlite::params![input.comment_id, input.page_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let (thread_id, member_id, agent_id) = found.ok_or_else(no_such_comment)?;
    if !same_person(principal, member_id.as_deref(), agent_id.as_deref()) {
        return Err(OpError::NotPermitted("Only whoever wrote the Comment can edit it.".into()));
    }
    let (before, resolved_at): (String, Option<i64>) = db.query_row(
        "SELECT comments.markdown, comment_threads.resolved_at
         FROM comments JOIN comment_threads ON comment_threads.id = comments.thread_id
         WHERE comments.id = ?1",
        [&input.comment_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let blocks = valid_text(&input.text)?;
    let markdown = crate::markdown::to_markdown(&blocks);
    // Sending the text it already holds is no edit: it is not marked as one.
    let changed = markdown != before;
    let mut newly_mentioned = Vec::new();
    if changed {
        let transaction = db.unchecked_transaction()?;
        let mentioned_before: HashSet<String> = transaction
            .prepare("SELECT person_id FROM comment_mentions WHERE comment_id = ?1")?
            .query_map([&input.comment_id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        transaction.execute(
            "UPDATE comments SET markdown = ?1, edited_at = ?2 WHERE id = ?3",
            rusqlite::params![markdown, core.now(), input.comment_id],
        )?;
        // The Thread waits for whom the Comment mentions now, and no longer
        // for someone whose Mention is gone.
        transaction.execute("DELETE FROM comment_mentions WHERE comment_id = ?1", [&input.comment_id])?;
        for person_id in crate::model::mentioned_people(&blocks) {
            transaction.execute(
                "INSERT INTO comment_mentions (comment_id, person_id) VALUES (?1, ?2)",
                rusqlite::params![input.comment_id, person_id],
            )?;
            if !mentioned_before.contains(&person_id) {
                newly_mentioned.push(person_id);
            }
        }
        transaction.commit()?;
    }
    drop(db);
    let passages = passages_of(core, &input.page_id)?;
    let edited = thread(&core.db(), principal, role, &thread_id, resolved_at, &passages)?;
    if changed {
        // Also so the Page links an edit added or took out count as Backlinks, or no longer do.
        comments_changed(core, &input.page_id);
        tell_the_people_concerned(core, &input.page_id, &input.comment_id, Concerned::Only(newly_mentioned));
    }
    Ok(edited.into())
}

/// What follows every change to a Page's Comments: whoever has the Page open
/// is told, and its Backlinks learn of the Page links that came or went.
fn comments_changed(core: &Core, page_id: &str) {
    core.live().comments_changed(page_id);
    core.page_changed(page_id);
}

/// Whether the principal reads the Comments of the Pages they can read:
/// everyone with an account, and nobody without one.
pub(super) fn readable_by(principal: &Principal) -> bool {
    areas::signed_in(principal).is_ok()
}

/// The Pages the Comments of a Page link to, each once, as they count for
/// Backlinks: those of open Threads, since a resolved Thread is out of the
/// way and its links with it, and no deleted Comment's.
pub(super) fn linked_pages(db: &Connection, page_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut statement = db.prepare(
        "SELECT comments.markdown
         FROM comments JOIN comment_threads ON comment_threads.id = comments.thread_id
         WHERE comment_threads.page_id = ?1 AND comment_threads.resolved_at IS NULL AND comments.deleted_at IS NULL
         ORDER BY comments.written_at, comments.rowid",
    )?;
    let mut linked: Vec<String> = Vec::new();
    for markdown in statement.query_map([page_id], |row| row.get::<_, String>(0))? {
        for linked_page in crate::model::linked_pages(&crate::markdown::from_markdown(&markdown?)) {
            if !linked.contains(&linked_page) {
                linked.push(linked_page);
            }
        }
    }
    Ok(linked)
}

pub fn list_waiting_threads(core: &Core, principal: &Principal, _: Nothing) -> OpResult<WaitingThreads> {
    areas::signed_in(principal)?;
    // A standalone Agent is never mentioned and is mailed nothing.
    let Principal::Member { id: me, .. } = principal else {
        return Ok(WaitingThreads { threads: Vec::new() }.into());
    };
    let db = core.db();
    let mut statement = db.prepare(
        "SELECT DISTINCT comment_threads.id, comment_threads.page_id, nodes.title, comment_threads.quote
         FROM comment_threads
         JOIN nodes ON nodes.id = comment_threads.page_id
         JOIN comments ON comments.thread_id = comment_threads.id
         LEFT JOIN comment_mentions ON comment_mentions.comment_id = comments.id
         WHERE comment_threads.resolved_at IS NULL
           AND (comments.member_id = ?1 OR comment_mentions.person_id = ?1)",
    )?;
    let candidates = statement
        .query_map([me], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, Option<String>>(3)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mentioning_me: HashSet<String> = db
        .prepare("SELECT comment_id FROM comment_mentions WHERE person_id = ?1")?
        .query_map([me], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let mut waiting = Vec::new();
    for (thread_id, page_id, page_title, quote) in candidates {
        // Asked of each Page as it is now: access may have gone since.
        let Some(role) = permissions::role_on(&db, principal, &page_id)? else { continue };
        let comments = stored_comments(&db, &thread_id)?;
        let last_own = comments.iter().rposition(|comment| !comment.deleted && comment.member_id.as_deref() == Some(me.as_str()));
        let after = last_own.map_or(0, |own| own + 1);
        let newest = comments[after..].iter().rev().find(|comment| {
            !comment.deleted
                // What an import brought in makes no Thread wait for anyone.
                && !comment.imported
                && comment.member_id.as_deref() != Some(me.as_str())
                && (last_own.is_some() || mentioning_me.contains(&comment.id))
        });
        if let Some(newest) = newest {
            let comment = shown(&db, principal, role, newest)?;
            let quote = quote.as_deref().map(shown_quote);
            waiting.push(WaitingThread { page_id, page_title, thread_id, quote, comment });
        }
    }
    waiting.sort_by_key(|waiting| std::cmp::Reverse(waiting.comment.written_at));
    Ok(WaitingThreads { threads: waiting }.into())
}

/// A Page the principal can read; one they cannot is not found.
fn readable_page(db: &Connection, principal: &Principal, page_id: &str) -> Result<tree::ReadableEntry, OpError> {
    tree::readable_entry(db, principal, page_id, Some(Kind::Page))
}

/// Fails unless the Thread is one of the Page's.
fn thread_on_page(db: &Connection, page_id: &str, thread_id: &str) -> Result<(), OpError> {
    let found: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM comment_threads WHERE id = ?1 AND page_id = ?2)",
        rusqlite::params![thread_id, page_id],
        |row| row.get(0),
    )?;
    if found {
        Ok(())
    } else {
        Err(OpError::NotFound("There is no such Thread on this Page.".into()))
    }
}

fn no_such_comment() -> OpError {
    OpError::NotFound("There is no such Comment on this Page.".into())
}

/// The Threads of a Page with when each was resolved, the oldest first.
fn threads_of(db: &Connection, page_id: &str) -> rusqlite::Result<Vec<(String, Option<i64>)>> {
    let mut statement =
        db.prepare("SELECT id, resolved_at FROM comment_threads WHERE page_id = ?1 ORDER BY started_at, rowid")?;
    let threads = statement.query_map([page_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    threads.collect()
}

/// A Comment as it is stored.
pub(super) struct Stored {
    pub(super) id: String,
    pub(super) markdown: String,
    pub(super) written_at: i64,
    pub(super) deleted: bool,
    pub(super) member_id: Option<String>,
    pub(super) agent_id: Option<String>,
    pub(super) author: Option<Author>,
    /// Who wrote it, by name only, where an import brought it in and no
    /// account here is its author.
    pub(super) named_author: Option<NamedAuthor>,
    /// Whether an import brought it in.
    pub(super) imported: bool,
    pub(super) edited_at: Option<i64>,
}

/// The Comments of a Thread in the order they were written.
pub(super) fn stored_comments(db: &Connection, thread_id: &str) -> rusqlite::Result<Vec<Stored>> {
    let mut statement = db.prepare(
        "SELECT comments.id, comments.markdown, comments.written_at, comments.deleted_at IS NOT NULL,
                comments.member_id, comments.agent_id,
                members.id, members.name, comments.agent, agents.id, agents.name, comments.edited_at,
                comments.author_name, comments.import_id IS NOT NULL
         FROM comments
         LEFT JOIN members ON members.id = comments.member_id
         LEFT JOIN agents ON agents.id = comments.agent_id
         WHERE comments.thread_id = ?1
         ORDER BY comments.written_at, comments.rowid",
    )?;
    let comments = statement.query_map([thread_id], |row| {
        let author = stored_author(row, 6)?;
        // Kept as the author is: the person's name, with the Agent that
        // wrote for them if one did, or no person for a standalone Agent.
        let named_author = match (row.get::<_, Option<String>>(12)?, row.get::<_, String>(8)?) {
            _ if author.is_some() => None,
            (None, _) => None,
            (Some(name), agent) if agent.is_empty() => Some(NamedAuthor::Member { name }),
            (Some(member_name), name) if member_name.is_empty() => Some(NamedAuthor::Agent { name }),
            (Some(member_name), name) => Some(NamedAuthor::AgentForMember { name, member_name }),
        };
        Ok(Stored {
            id: row.get(0)?,
            markdown: row.get(1)?,
            written_at: row.get(2)?,
            deleted: row.get(3)?,
            member_id: row.get(4)?,
            agent_id: row.get(5)?,
            author,
            edited_at: row.get(11)?,
            named_author,
            imported: row.get(13)?,
        })
    })?;
    comments.collect()
}

/// A Thread as the principal, holding `role` on its Page, is shown it, with
/// the passages of its Page's Threads as they are now.
fn thread(
    db: &Connection,
    principal: &Principal,
    role: Role,
    thread_id: &str,
    resolved_at: Option<i64>,
    passages: &HashMap<String, Passage>,
) -> Result<Thread, OpError> {
    let comments = stored_comments(db, thread_id)?
        .iter()
        .map(|comment| shown(db, principal, role, comment))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Thread {
        id: thread_id.to_string(),
        resolved_at,
        may_resolve: may_resolve(db, principal, role, thread_id)?,
        passage: passages.get(thread_id).cloned(),
        comments,
    })
}

/// The passage of each Thread of a Page about one, by Thread, as it is now.
/// Only reads: the open Page follows its passages (`passage::Followed`) and
/// stores the positions of those it finds again as it is saved. Not asked
/// while the database is held, so neither waits for the other.
fn passages_of(core: &Core, page_id: &str) -> Result<HashMap<String, Passage>, OpError> {
    let stored = stored_passages(&core.db(), page_id)?;
    if stored.is_empty() {
        return Ok(HashMap::new());
    }
    let open = core.live().open(page_id)?;
    let mut now: HashMap<String, (bool, Vec<u8>, Vec<u8>)> =
        core.live().passages(&open).into_iter().map(|(thread_id, in_page, start, end)| (thread_id, (in_page, start, end))).collect();
    let mut passages = HashMap::new();
    for (thread_id, quote, start, end) in stored {
        // One whose stored positions cannot be read is not followed.
        let (in_page, start, end) = now.remove(&thread_id).unwrap_or((false, start, end));
        let anchor = Anchor { start: BASE64.encode(start), end: BASE64.encode(end) };
        passages.insert(thread_id, Passage { quote, in_page, anchor });
    }
    Ok(passages)
}

/// The passages of a Page's Threads as stored.
fn stored_passages(db: &Connection, page_id: &str) -> rusqlite::Result<Vec<crate::passage::Stored>> {
    let mut statement = db.prepare(
        "SELECT id, quote, passage_start, passage_end FROM comment_threads
         WHERE page_id = ?1 AND quote IS NOT NULL AND passage_start IS NOT NULL AND passage_end IS NOT NULL",
    )?;
    let rows = statement.query_map([page_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
    rows.collect()
}

/// The passage a new Comment starts a Thread about, with the text it quotes:
/// where the editor says it is, or where the quote occurs in the Page.
fn passage_of(core: &Core, principal: &Principal, input: &NewComment) -> Result<Option<(String, crate::passage::Anchor)>, OpError> {
    let Some(quote) = &input.quote else {
        if input.anchor.is_some() || input.section.is_some() || input.section_occurrence.is_some() {
            return Err(OpError::InvalidInput("Give the quote of the passage the Comment is about.".into()));
        }
        return Ok(None);
    };
    if input.thread_id.is_some() {
        return Err(OpError::InvalidInput(
            "A reply is about what its Thread is about. Leave out the quote, or start a Thread of its own.".into(),
        ));
    }
    let quote = quote.trim();
    if quote.is_empty() {
        return Err(OpError::InvalidInput("Quote the passage the Comment is about, or leave out the quote.".into()));
    }
    if input.section_occurrence.is_some() && input.section.is_none() {
        return Err(OpError::InvalidInput("Give the Section whose occurrence section_occurrence counts, or leave it out.".into()));
    }
    if input.anchor.is_some() && input.section.is_some() {
        return Err(OpError::InvalidInput("Give either the anchor of the passage or its Section, not both.".into()));
    }
    if let Some(anchor) = &input.anchor {
        let decoded = BASE64
            .decode(&anchor.start)
            .ok()
            .zip(BASE64.decode(&anchor.end).ok())
            .and_then(|(start, end)| crate::passage::Anchor::decode(&start, &end));
        // The positions must hold the quoted text, so no Thread shows a quote
        // the Page never said. The editor's last edits may still be on their
        // way; it sends the Comment again after a moment when this refuses.
        let says = decoded.as_ref().is_some_and(|anchor| {
            core.live().open(&input.page_id).is_ok_and(|open| crate::passage::Reading::of(&open.doc).says(anchor, quote))
        });
        return match decoded {
            // A long selection is kept, with the start of its text.
            Some(anchor) if says => Ok(Some((shortened(quote, MAX_QUOTE_LENGTH - 1), anchor))),
            _ => Err(OpError::InvalidInput("Select the passage again.".into())),
        };
    }
    if quote.chars().count() > MAX_QUOTE_LENGTH {
        return Err(OpError::InvalidInput(format!("Quote at most {MAX_QUOTE_LENGTH} characters of the passage.")));
    }
    let open = core.live().open(&input.page_id)?;
    // Read, and let go of, before anything else waits for the database.
    let (top_blocks, found) = {
        let reading = crate::passage::Reading::of(&open.doc);
        (reading.top_blocks().to_vec(), reading.find(quote))
    };
    let (found, in_section) = match &input.section {
        None => (found, None),
        Some(heading) => {
            // The Sections as `replace_section` finds them, among the blocks at the top of the Page.
            let blocks: Vec<Block> = top_blocks
                .into_iter()
                .map(|block| match block {
                    crate::passage::TopBlock::Heading { level, content } => Block::Heading { level, content },
                    crate::passage::TopBlock::Other => Block::Paragraph(Vec::new()),
                })
                .collect();
            let names = super::links::Shown::of(core, principal, &blocks)?;
            let range = super::content::section(&blocks, heading, input.section_occurrence, &names)?;
            (found.into_iter().filter(|found| range.contains(&found.top_block)).collect(), Some(heading.trim()))
        }
    };
    let quoted = format!("\u{201c}{}\u{201d}", shortened(quote, 60));
    match (found.len(), in_section) {
        (1, _) => Ok(found.into_iter().next().map(|found| (quote.to_string(), found.anchor))),
        (0, None) => Err(OpError::InvalidInput(format!(
            "The Page does not say {quoted}. Quote the passage exactly as it reads, without Markdown formatting. A Mention, a Page link or a Status inside a passage is not part of its quote: quote the text before or after it."
        ))),
        (0, Some(heading)) => Err(OpError::InvalidInput(format!(
            "The Section \u{201c}{heading}\u{201d} does not say {quoted}. Quote the passage exactly as it reads, without Markdown formatting, and give the Section it is in. A Mention, a Page link or a Status inside a passage is not part of its quote: quote the text before or after it."
        ))),
        (count, None) => Err(OpError::InvalidInput(format!(
            "The Page says {quoted} {count} times. Give the Section it is in, or quote more of the text around it."
        ))),
        (count, Some(heading)) => Err(OpError::InvalidInput(format!(
            "The Section \u{201c}{heading}\u{201d} says {quoted} {count} times. Quote more of the text around it."
        ))),
    }
}

/// The start of a text, with an ellipsis when there is more.
pub(super) fn shortened(text: &str, length: usize) -> String {
    if text.chars().count() <= length {
        text.to_string()
    } else {
        format!("{}\u{2026}", text.chars().take(length).collect::<String>())
    }
}

/// A passage as a mail and the start screen show it: on one line, and a long
/// one cut at the end of the last word that fits, with an ellipsis.
fn shown_quote(quote: &str) -> String {
    let words: Vec<&str> = quote.split_whitespace().collect();
    let whole = words.join(" ");
    if whole.chars().count() <= MAX_SHOWN_QUOTE_LENGTH {
        return whole;
    }
    let mut fitting = String::new();
    let mut length = 0;
    for word in words {
        let longer = length + usize::from(length > 0) + word.chars().count();
        if longer > MAX_SHOWN_QUOTE_LENGTH {
            break;
        }
        if length > 0 {
            fitting.push(' ');
        }
        fitting.push_str(word);
        length = longer;
    }
    if fitting.is_empty() {
        // One word longer than all that is shown.
        return shortened(&whole, MAX_SHOWN_QUOTE_LENGTH);
    }
    format!("{fitting}\u{2026}")
}

/// Whether the principal, holding `role` on the Page, may resolve and reopen
/// the Thread. Through a read-only Token nobody may.
fn may_resolve(db: &Connection, principal: &Principal, role: Role, thread_id: &str) -> rusqlite::Result<bool> {
    if may_change(principal).is_err() {
        return Ok(false);
    }
    if role >= Role::Write {
        return Ok(true);
    }
    let starter: Option<(Option<String>, Option<String>)> = db
        .query_row(
            "SELECT member_id, agent_id FROM comments WHERE thread_id = ?1 ORDER BY written_at, rowid LIMIT 1",
            [thread_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(starter.is_some_and(|(member_id, agent_id)| same_person(principal, member_id.as_deref(), agent_id.as_deref())))
}

/// Whether the principal is who wrote a Comment: the same Member or Guest,
/// themself or through an Agent acting for them, or the same standalone Agent.
fn same_person(principal: &Principal, member_id: Option<&str>, agent_id: Option<&str>) -> bool {
    match principal {
        Principal::Member { id, .. } => member_id == Some(id.as_str()),
        Principal::Agent { id, .. } => agent_id == Some(id.as_str()),
        Principal::Anonymous | Principal::PublicReader | Principal::ShareReader { .. } | Principal::Operator => false,
    }
}

/// A stored Comment as the principal, holding `role` on its Page, is shown it.
fn shown(db: &Connection, principal: &Principal, role: Role, comment: &Stored) -> Result<Comment, OpError> {
    if comment.deleted {
        return Ok(Comment {
            id: comment.id.clone(),
            written_at: comment.written_at,
            author: None,
            deleted: true,
            markdown: String::new(),
            paragraphs: Vec::new(),
            may_delete: false,
            edited_at: None,
            may_edit: false,
            named_author: None,
        });
    }
    let blocks = crate::markdown::from_markdown(&comment.markdown);
    let own = same_person(principal, comment.member_id.as_deref(), comment.agent_id.as_deref());
    Ok(Comment {
        id: comment.id.clone(),
        written_at: comment.written_at,
        author: comment.author.clone(),
        deleted: false,
        markdown: markdown_for(db, principal, &blocks)?,
        paragraphs: paragraphs(db, principal, &blocks)?,
        may_delete: may_change(principal).is_ok() && (role == Role::Admin || own),
        edited_at: comment.edited_at,
        may_edit: may_change(principal).is_ok() && own,
        named_author: comment.named_author.clone(),
    })
}

/// The Markdown of a Comment as `reader` sees it: a Page link with the title
/// they may see or NO_ACCESS, a Mention with the person's current name, as
/// in content (`links.rs`).
pub(super) fn markdown_for(db: &Connection, reader: &Principal, blocks: &[Block]) -> rusqlite::Result<String> {
    let titles: std::collections::HashMap<String, String> = crate::model::linked_pages(blocks)
        .into_iter()
        .map(|page_id| {
            let title = super::links::readable_title(db, reader, &page_id)?.unwrap_or_else(|| NO_ACCESS.into());
            Ok((page_id, title))
        })
        .collect::<rusqlite::Result<_>>()?;
    let names: std::collections::HashMap<String, String> = crate::model::mentioned_people(blocks)
        .into_iter()
        .filter_map(|person_id| profiles::name_of(db, &person_id).map(|name| name.map(|name| (person_id, name))).transpose())
        .collect::<rusqlite::Result<_>>()?;
    Ok(crate::markdown::to_markdown_with_link_texts(blocks, &|linked| match linked {
        Linked::Page(page_id) => titles.get(page_id).cloned(),
        Linked::Person(person_id) => names.get(person_id).cloned(),
    }))
}

/// The paragraphs of a Comment in pieces, as `reader` is shown them.
fn paragraphs(db: &Connection, reader: &Principal, blocks: &[Block]) -> rusqlite::Result<Vec<Vec<Piece>>> {
    let mut paragraphs = Vec::new();
    for block in blocks {
        let Block::Paragraph(content) = block else { continue };
        let mut pieces = Vec::new();
        for inline in content {
            pieces.push(match inline {
                Inline::Text { text, marks } => Piece::Text {
                    text: text.clone(),
                    bold: marks.bold,
                    italic: marks.italic,
                    strike: marks.strike,
                    code: marks.code,
                    link: marks.link.clone(),
                },
                Inline::HardBreak => Piece::Break,
                Inline::PageLink { page_id } => Piece::PageLink {
                    page_id: page_id.clone(),
                    title: super::links::readable_title(db, reader, page_id)?,
                },
                Inline::Mention { person_id } => {
                    Piece::Mention { person_id: person_id.clone(), name: profiles::name_of(db, person_id)? }
                }
                // Refused when the Comment was written.
                Inline::Image { .. } | Inline::UnknownDirective { .. } | Inline::Status { .. } => continue,
            });
        }
        paragraphs.push(pieces);
    }
    Ok(paragraphs)
}

/// The text of a Comment as content, refused when it is blank, too long or
/// more than running text in paragraphs.
pub(super) fn valid_text(text: &str) -> Result<Vec<Block>, OpError> {
    let blocks = crate::markdown::from_markdown(text.trim());
    // Counted as it is kept, without what Page links and Mentions say: an
    // edit sends them back with the titles and names they were shown with.
    if crate::markdown::to_markdown(&blocks).chars().count() > MAX_COMMENT_LENGTH {
        return Err(OpError::InvalidInput(format!(
            "Keep a Comment to at most {MAX_COMMENT_LENGTH} characters."
        )));
    }
    if blocks.is_empty() {
        return Err(OpError::InvalidInput("Write the text of the Comment.".into()));
    }
    let running_text = blocks.iter().all(|block| match block {
        Block::Paragraph(content) => content.iter().all(|inline| match inline {
            Inline::Text { marks, .. } => {
                !marks.link.as_deref().is_some_and(|link| link.starts_with("/api/attachments/"))
            }
            Inline::HardBreak | Inline::PageLink { .. } | Inline::Mention { .. } => true,
            Inline::Image { .. } | Inline::UnknownDirective { .. } | Inline::Status { .. } => false,
        }),
        _ => false,
    });
    if !running_text {
        return Err(OpError::InvalidInput(
            "A Comment holds running text in paragraphs, with links and Mentions. Leave out headings, lists, quotes, tables, code blocks, images and Attachments.".into(),
        ));
    }
    Ok(blocks)
}

/// Whom a Comment is mailed to.
enum Concerned {
    /// Whom a new Comment mentions and, for a reply, who wrote earlier in its Thread.
    ByANewComment,
    /// Only these people: those an edit mentions that the Comment did not before.
    Only(Vec<String>),
}

/// Mails each person a Comment concerns, when Turtle sends mail: whom a new
/// one mentions and, for a reply, who wrote earlier in its Thread; whom an
/// edited one mentions only now. Never its own
/// author, an Agent, someone deactivated, someone who may not read the
/// Page or someone who turned these mails off. Sent after the operation has
/// answered, so commenting never waits for the mail server or fails with it.
fn tell_the_people_concerned(core: &Core, page_id: &str, comment_id: &str, concerned: Concerned) {
    if core.mailer().is_none() {
        return;
    }
    let (page_id, comment_id) = (page_id.to_string(), comment_id.to_string());
    core.in_background(move |core| {
        let mails = match mails_about(core, &page_id, &comment_id, concerned) {
            Ok(mails) => mails,
            Err(error) => {
                eprintln!("telling people about a Comment failed: {error:#}");
                return;
            }
        };
        let Some(mailer) = core.mailer() else { return };
        for mail in mails {
            if let Err(error) = mailer.send(&mail) {
                eprintln!("telling someone about a Comment failed: {error:#}");
            }
        }
    });
}

/// The mails a Comment calls for, one per person it concerns.
fn mails_about(core: &Core, page_id: &str, comment_id: &str, concerned: Concerned) -> anyhow::Result<Vec<Mail>> {
    let link = members::full_address(core, &format!("/p/{page_id}#comment-{comment_id}"))
        .map_err(|_| anyhow::anyhow!("Turtle sends mail but has no public URL to link to"))?;
    // Where the person turns these mails off: Settings, Notifications.
    let turtle = members::full_address(core, "/settings/you/notifications")
        .map_err(|_| anyhow::anyhow!("Turtle sends mail but has no public URL to link to"))?;
    let db = core.db();
    let found: Option<(String, String, Option<String>)> = db
        .query_row(
            "SELECT comments.thread_id, nodes.title, comment_threads.quote FROM comments
             JOIN comment_threads ON comment_threads.id = comments.thread_id
             JOIN nodes ON nodes.id = comment_threads.page_id
             WHERE comments.id = ?1 AND comments.deleted_at IS NULL",
            [comment_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    // Deleted again before the mail went.
    let Some((thread_id, page_title, quote)) = found else { return Ok(Vec::new()) };
    // The passage as the Thread quoted it: the mail does not look up whether
    // the Page still says it.
    let passage = quote.as_deref().map(shown_quote);
    let comments = stored_comments(&db, &thread_id)?;
    let Some(position) = comments.iter().position(|comment| comment.id == comment_id) else { return Ok(Vec::new()) };
    let comment = &comments[position];
    let Some(author) = &comment.author else { return Ok(Vec::new()) };
    let blocks = crate::markdown::from_markdown(&comment.markdown);
    let concerned = match concerned {
        // The Comment may have been edited again since: only whom it still mentions.
        Concerned::Only(people) => {
            let mentioned = crate::model::mentioned_people(&blocks);
            people.into_iter().filter(|person_id| mentioned.contains(person_id)).collect()
        }
        Concerned::ByANewComment => {
            let mut concerned: Vec<String> = crate::model::mentioned_people(&blocks);
            for earlier in comments[..position].iter().filter(|earlier| !earlier.deleted) {
                if let Some(member_id) = &earlier.member_id {
                    if !concerned.contains(member_id) {
                        concerned.push(member_id.clone());
                    }
                }
            }
            concerned
        }
    };
    let mut mails = Vec::new();
    for person_id in concerned {
        if comment.member_id.as_deref() == Some(person_id.as_str()) {
            continue;
        }
        let person: Option<(String, bool)> = db
            .query_row(
                "SELECT email, workspace_admin FROM members WHERE id = ?1 AND deactivated_at IS NULL AND comment_mails",
                [&person_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((email, workspace_admin)) = person else { continue };
        let reader = Principal::Member { id: person_id.clone(), workspace_admin, session: None, token: None };
        if permissions::role_on(&db, &reader, page_id)?.is_none() {
            continue;
        }
        let language = accounts::chosen_language(&db, &person_id)?.unwrap_or(InterfaceLanguage::En);
        let mut text = plain_text(&paragraphs(&db, &reader, &blocks)?);
        if let Some(passage) = &passage {
            // Set off the way plain-text mail quotes, ahead of the Comment about it.
            text = format!("> {passage}\n\n{text}");
        }
        let author = author_in_words(language, author);
        let values = [("author", author.as_str()), ("page", page_title.as_str()), ("text", text.trim_end()), ("link", link.as_str())];
        mails.push(Mail {
            to: email,
            subject: i18n::text(language, "mail.comment.subject", &values),
            body: i18n::text(language, "mail.comment.body", &values)
                + &i18n::text(language, "mail.comment.turn_off", &[("turtle", turtle.as_str())]),
        });
    }
    Ok(mails)
}

/// A Comment's paragraphs as a plain-text mail quotes them: Page titles and
/// names as shown, `@` before a name, a web or mail address after its text.
fn plain_text(paragraphs: &[Vec<Piece>]) -> String {
    let mut quoted = Vec::new();
    for pieces in paragraphs {
        let mut paragraph = String::new();
        for piece in pieces {
            match piece {
                Piece::Text { text, link, .. } => {
                    paragraph.push_str(text);
                    let web = ["https:", "http:", "mailto:"];
                    if let Some(link) = link.as_deref().filter(|link| web.iter().any(|scheme| link.starts_with(scheme))) {
                        if link != text && link.strip_prefix("mailto:") != Some(text.as_str()) {
                            paragraph.push_str(&format!(" <{link}>"));
                        }
                    }
                }
                Piece::PageLink { title, .. } => paragraph.push_str(title.as_deref().unwrap_or(NO_ACCESS)),
                Piece::Mention { name, .. } => {
                    if let Some(name) = name {
                        paragraph.push('@');
                        paragraph.push_str(name);
                    }
                }
                Piece::Break => paragraph.push('\n'),
            }
        }
        quoted.push(paragraph);
    }
    quoted.join("\n\n")
}

/// Who wrote a Comment, for a mail: an Agent says that it is one.
fn author_in_words(language: InterfaceLanguage, author: &Author) -> String {
    match author {
        Author::Member { name, .. } => name.clone(),
        Author::AgentForMember { name, member_name, .. } => {
            i18n::text(language, "mail.comment.agent_for", &[("agent", name), ("person", member_name)])
        }
        Author::Agent { name, .. } => i18n::text(language, "mail.comment.agent", &[("agent", name)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::fake::FakeMailer;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::content::{get_page_markdown, replace_page, NewContent, OfPage};
    use crate::ops::moves::{move_entry, MoveEntry, Place};
    use crate::ops::permissions::Holder;
    use crate::ops::testing::{fresh, fresh_with_mail, give_role, guest, member, TestCore};
    use crate::ops::trash::{delete_from_trash, move_to_trash, restore_from_trash, EntryId};
    use crate::ops::tree::{create_page, NewEntry};
    use crate::ops::versions::{list_versions, VersionsOfPage};
    use crate::ops::{catalogue, TokenLimits};
    use serde_json::json;

    fn area(core: &Core, admin: &Principal, name: &str) -> String {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output.id
    }

    fn page(core: &Core, writer: &Principal, area_id: &str, title: &str) -> String {
        let entry = NewEntry { area_id: area_id.into(), parent_id: None, title: title.into() };
        create_page(core, writer, entry.into()).unwrap().output.id
    }

    fn id_of(principal: &Principal) -> String {
        match principal {
            Principal::Member { id, .. } | Principal::Agent { id, .. } => id.clone(),
            _ => panic!("nobody"),
        }
    }

    fn comment(core: &Core, by: &Principal, page_id: &str, text: &str) -> Thread {
        let input = NewComment { page_id: page_id.into(), text: text.into(), thread_id: None, ..NewComment::default() };
        add_comment(core, by, input).unwrap().output
    }

    fn reply(core: &Core, by: &Principal, page_id: &str, thread_id: &str, text: &str) -> Result<Thread, OpError> {
        let input = NewComment { page_id: page_id.into(), text: text.into(), thread_id: Some(thread_id.into()), ..NewComment::default() };
        add_comment(core, by, input).map(|reply| reply.output)
    }

    fn listed(core: &Core, reader: &Principal, page_id: &str, include_resolved: bool) -> PageComments {
        list_comments(core, reader, CommentsOfPage { page_id: page_id.into(), include_resolved }).unwrap().output
    }

    /// Each Thread as the Markdown of its Comments, a deleted one as "(deleted)".
    fn texts(core: &Core, reader: &Principal, page_id: &str) -> Vec<Vec<String>> {
        listed(core, reader, page_id, true)
            .threads
            .into_iter()
            .map(|thread| {
                thread
                    .comments
                    .into_iter()
                    .map(|comment| if comment.deleted { "(deleted)".into() } else { comment.markdown.trim_end().to_string() })
                    .collect()
            })
            .collect()
    }

    fn of_page(page_id: &str, thread_id: &str) -> ThreadOfPage {
        ThreadOfPage { page_id: page_id.into(), thread_id: thread_id.into() }
    }

    fn deleting(page_id: &str, comment_id: &str) -> CommentOfPage {
        CommentOfPage { page_id: page_id.into(), comment_id: comment_id.into() }
    }

    /// A standalone Agent holding `role` on the Area.
    fn agent(core: &Core, area_id: &str, name: &str, role: Role) -> Principal {
        let id = format!("agent-{}", name.to_lowercase());
        let db = core.db();
        db.execute("INSERT INTO agents (id, name, created_at) VALUES (?1, ?2, 0)", rusqlite::params![id, name]).unwrap();
        let root = tree::root_of(&db, area_id).unwrap();
        permissions::grant(&db, &root, &Holder::Agent(id.clone()), role).unwrap();
        Principal::Agent { id, token: TokenLimits { id: format!("token-{name}"), read_only: false, areas: None } }
    }

    /// The person acting through a Token of theirs called `name`.
    fn through_token(core: &Core, person: &Principal, name: &str, read_only: bool) -> Principal {
        let id = id_of(person);
        let token_id = format!("token-{}", name.to_lowercase());
        core.db()
            .execute(
                "INSERT INTO tokens (id, member_id, name, secret_digest, read_only, all_areas, created_at)
                 VALUES (?1, ?2, ?3, ?1, ?4, 1, 0)",
                rusqlite::params![token_id, id, name, read_only],
            )
            .unwrap();
        Principal::Member {
            id,
            workspace_admin: false,
            session: None,
            token: Some(TokenLimits { id: token_id, read_only, areas: None }),
        }
    }

    struct Engineering {
        core: TestCore,
        grace: Principal,
        area_id: String,
        page_id: String,
    }

    /// Grace, Admin of the Area Engineering with the Page Deploy in it.
    fn engineering() -> Engineering {
        with_core(fresh())
    }

    fn with_core(core: TestCore) -> Engineering {
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let page_id = page(&core, &grace, &area_id, "Deploy");
        Engineering { core, grace, area_id, page_id }
    }

    #[test]
    fn members_guests_and_agents_with_read_comment_reply_and_see_each_others_comments() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);
        let gus = guest(&core, "Gus");
        give_role(&core, &area_id, &gus, Role::Read);
        let reviewer = agent(&core, &area_id, "Reviewer", Role::Read);
        let claude = through_token(&core, &ken, "Claude", false);

        let started = comment(&core, &ken, &page_id, "Is the *rollback* step still right?");
        reply(&core, &gus, &page_id, &started.id, "It was last week.").unwrap();
        reply(&core, &reviewer, &page_id, &started.id, "Step 3 names an old host.").unwrap();
        reply(&core, &claude, &page_id, &started.id, "I checked the hosts.").unwrap();

        for reader in [&grace, &ken, &gus, &reviewer] {
            let seen = listed(&core, reader, &page_id, false);
            assert_eq!(seen.threads.len(), 1);
            let authors: Vec<Option<Author>> = seen.threads[0].comments.iter().map(|comment| comment.author.clone()).collect();
            assert_eq!(
                authors,
                [
                    Some(Author::Member { id: "member-ken".into(), name: "Ken".into() }),
                    Some(Author::Member { id: "guest-gus".into(), name: "Gus".into() }),
                    Some(Author::Agent { id: "agent-reviewer".into(), name: "Reviewer".into() }),
                    Some(Author::AgentForMember { name: "Claude".into(), member_id: "member-ken".into(), member_name: "Ken".into() }),
                ]
            );
        }
        assert_eq!(
            texts(&core, &grace, &page_id),
            [["Is the *rollback* step still right?", "It was last week.", "Step 3 names an old host.", "I checked the hosts."]]
        );
        let first = &listed(&core, &grace, &page_id, false).threads[0].comments[0];
        assert_eq!(
            first.paragraphs,
            [vec![
                Piece::Text { text: "Is the ".into(), bold: false, italic: false, strike: false, code: false, link: None },
                Piece::Text { text: "rollback".into(), bold: false, italic: true, strike: false, code: false, link: None },
                Piece::Text { text: " step still right?".into(), bold: false, italic: false, strike: false, code: false, link: None },
            ]]
        );
    }

    #[test]
    fn without_read_every_comment_operation_answers_like_a_page_that_does_not_exist() {
        let Engineering { core, grace, page_id, .. } = engineering();
        let started = comment(&core, &grace, &page_id, "Check the hosts.");
        let ken = member(&core, "Ken", false);
        let comment_id = started.comments[0].id.clone();

        let refusals = [
            list_comments(&core, &ken, CommentsOfPage { page_id: page_id.clone(), include_resolved: true }).map(|_| ()),
            add_comment(&core, &ken, NewComment { page_id: page_id.clone(), text: "".into(), thread_id: None, ..NewComment::default() }).map(|_| ()),
            reply(&core, &ken, &page_id, &started.id, "Me too.").map(|_| ()),
            resolve_thread(&core, &ken, of_page(&page_id, &started.id)).map(|_| ()),
            reopen_thread(&core, &ken, of_page(&page_id, &started.id)).map(|_| ()),
            delete_comment(&core, &ken, deleting(&page_id, &comment_id)).map(|_| ()),
            list_comments(&core, &ken, CommentsOfPage { page_id: "no-such-page".into(), include_resolved: false }).map(|_| ()),
        ];
        for refused in refusals {
            let refused = refused.unwrap_err();
            assert_eq!((refused.kind(), refused.message()), ("not_found", "There is no such Page."));
        }
        let waiting = list_waiting_threads(&core, &ken, Nothing {}).unwrap().output;
        assert!(waiting.threads.is_empty());
    }

    #[test]
    fn nobody_without_an_account_gets_comments_and_a_read_only_token_writes_none() {
        let Engineering { mut core, grace, area_id, page_id } = engineering();
        core.core.set_public(true);
        comment(&core, &grace, &page_id, "Check the hosts.");
        let catalogue = catalogue();
        let link = catalogue.call(&core, &grace, "create_share_link", json!({"area_id": area_id})).unwrap().output;
        let secret = link["address"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
        let crate::ops::share_links::Opened::Reading(share_reader) = crate::ops::share_links::open(&core, &secret, |_| None).unwrap()
        else {
            panic!("the Share Link does not work");
        };

        for reader in [Principal::Anonymous, Principal::PublicReader, share_reader] {
            for (operation, input) in [
                ("list_comments", json!({"page_id": page_id})),
                ("list_waiting_threads", json!({})),
                ("add_comment", json!({"page_id": page_id, "text": "Hello"})),
            ] {
                let refused = catalogue.call(&core, &reader, operation, input).unwrap_err();
                assert_eq!((refused.kind(), refused.message()), ("not_permitted", "Sign in first."), "{operation}");
            }
        }
        let reading = through_token(&core, &grace, "Reader", true);
        let seen = catalogue.call(&core, &reading, "list_comments", json!({"page_id": page_id})).unwrap().output;
        assert_eq!(seen["threads"].as_array().unwrap().len(), 1);
        // Grace's own Thread, as an Admin, offers nothing a read-only Token could do.
        assert_eq!((&seen["threads"][0]["may_resolve"], &seen["threads"][0]["comments"][0]["may_delete"]), (&json!(false), &json!(false)));
        let refused = catalogue.call(&core, &reading, "add_comment", json!({"page_id": page_id, "text": "Hi"})).unwrap_err();
        assert_eq!(refused.message(), "This Token is read-only, so it cannot change anything.");
    }

    #[test]
    fn a_thread_is_resolved_and_reopened_by_whoever_started_it_and_by_writers_and_a_reply_reopens_it() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let (ken, linus, ada) = (member(&core, "Ken", false), member(&core, "Linus", false), member(&core, "Ada", false));
        give_role(&core, &area_id, &ken, Role::Read);
        give_role(&core, &area_id, &linus, Role::Read);
        give_role(&core, &area_id, &ada, Role::Write);
        let started = comment(&core, &ken, &page_id, "Is step 3 right?");
        let other = comment(&core, &grace, &page_id, "Add a diagram.");

        let refused = resolve_thread(&core, &linus, of_page(&page_id, &started.id)).unwrap_err();
        assert_eq!(
            (refused.kind(), refused.message()),
            ("not_permitted", "Only whoever started the Thread, or someone with the Write Role on the Page, can resolve it.")
        );
        assert!(!listed(&core, &linus, &page_id, false).threads[0].may_resolve);
        assert!(resolve_thread(&core, &ken, of_page(&page_id, &started.id)).unwrap().output.resolved_at.is_some());
        let refused = reopen_thread(&core, &linus, of_page(&page_id, &started.id)).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        reopen_thread(&core, &ada, of_page(&page_id, &started.id)).unwrap();
        resolve_thread(&core, &ada, of_page(&page_id, &started.id)).unwrap();
        resolve_thread(&core, &grace, of_page(&page_id, &other.id)).unwrap();

        let open = listed(&core, &linus, &page_id, false);
        assert_eq!((open.threads.len(), open.resolved_left_out), (0, 2));
        let replied = reply(&core, &linus, &page_id, &started.id, "Still wrong.").unwrap();
        assert_eq!(replied.resolved_at, None);
        let open = listed(&core, &linus, &page_id, false);
        assert_eq!((open.threads.len(), open.resolved_left_out), (1, 1));
        assert_eq!(listed(&core, &linus, &page_id, true).threads.len(), 2);
        let elsewhere = resolve_thread(&core, &grace, of_page(&page_id, "no-such-thread")).unwrap_err();
        assert_eq!((elsewhere.kind(), elsewhere.message()), ("not_found", "There is no such Thread on this Page."));
    }

    #[test]
    fn a_mail_quotes_a_comment_as_plain_text() {
        let text = |text: &str, link: Option<&str>| Piece::Text {
            text: text.into(),
            bold: true,
            italic: false,
            strike: false,
            code: false,
            link: link.map(Into::into),
        };
        let paragraphs = vec![
            vec![
                Piece::Mention { person_id: "member-ken".into(), name: Some("Ken".into()) },
                text(", see ", None),
                Piece::PageLink { page_id: "p1".into(), title: Some("Deploy".into()) },
                text(" and ", None),
                Piece::PageLink { page_id: "p2".into(), title: None },
            ],
            vec![
                text("the docs", Some("https://example.org/docs")),
                Piece::Break,
                text("https://example.org", Some("https://example.org")),
                text(" or ", None),
                text("here", Some("/p/p1")),
            ],
        ];
        assert_eq!(
            plain_text(&paragraphs),
            format!("@Ken, see Deploy and {NO_ACCESS}\n\nthe docs <https://example.org/docs>\nhttps://example.org or here")
        );
    }

    #[test]
    fn a_comment_is_deleted_by_its_author_or_an_admin_and_replies_keep_their_place() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let (ken, ada) = (member(&core, "Ken", false), member(&core, "Ada", false));
        give_role(&core, &area_id, &ken, Role::Read);
        give_role(&core, &area_id, &ada, Role::Write);
        let started = comment(&core, &ken, &page_id, "Is step 3 right?");
        let thread = reply(&core, &ada, &page_id, &started.id, "Yes.").unwrap();
        let thread = reply(&core, &ken, &page_id, &thread.id, "Thanks.").unwrap();
        let ids: Vec<String> = thread.comments.iter().map(|comment| comment.id.clone()).collect();

        let refused = delete_comment(&core, &ada, deleting(&page_id, &ids[0])).unwrap_err();
        assert_eq!(
            (refused.kind(), refused.message()),
            ("not_permitted", "Only whoever wrote the Comment, or an Admin of the Page, can delete it.")
        );
        let ken_sees = listed(&core, &ken, &page_id, false).threads[0].comments.iter().map(|c| c.may_delete).collect::<Vec<_>>();
        assert_eq!(ken_sees, [true, false, true]);
        delete_comment(&core, &ken, deleting(&page_id, &ids[0])).unwrap();
        assert_eq!(texts(&core, &grace, &page_id), [["(deleted)", "Yes.", "Thanks."]]);
        let placeholder = &listed(&core, &grace, &page_id, false).threads[0].comments[0];
        assert_eq!((placeholder.author.is_none(), placeholder.markdown.as_str(), placeholder.may_delete), (true, "", false));
        // Its author is gone with the text: Ken no longer started the Thread.
        assert!(!listed(&core, &ken, &page_id, false).threads[0].may_resolve);
        let kept: (Option<String>, Option<String>, String) = core
            .db()
            .query_row("SELECT member_id, agent_id, agent FROM comments WHERE id = ?1", [&ids[0]], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap();
        assert_eq!(kept, (None, None, String::new()));

        delete_comment(&core, &grace, deleting(&page_id, &ids[2])).unwrap();
        assert_eq!(texts(&core, &grace, &page_id), [["(deleted)", "Yes."]]);
        let again = delete_comment(&core, &grace, deleting(&page_id, &ids[2])).unwrap_err();
        assert_eq!((again.kind(), again.message()), ("not_found", "There is no such Comment on this Page."));
        delete_comment(&core, &ada, deleting(&page_id, &ids[1])).unwrap();
        assert_eq!(texts(&core, &grace, &page_id), Vec::<Vec<String>>::new(), "a Thread with nothing left is gone");
    }

    #[test]
    fn a_comment_is_running_text_and_shows_page_links_and_mentions_as_its_reader_may_see_them() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);
        let finance = area(&core, &grace, "Finance");
        let salaries = page(&core, &grace, &finance, "Salaries");
        let text = format!("Ask [@x](turtle:member/member-ken) about [x](turtle:{salaries}) and [the docs](https://example.org).");

        comment(&core, &grace, &page_id, &text);

        assert_eq!(
            texts(&core, &grace, &page_id),
            [[format!("Ask [@Ken](turtle:member/member-ken) about [Salaries](turtle:{salaries}) and [the docs](<https://example.org>).")]]
        );
        assert_eq!(
            texts(&core, &ken, &page_id),
            [[format!("Ask [@Ken](turtle:member/member-ken) about [No access](turtle:{salaries}) and [the docs](<https://example.org>).")]]
        );
        let pieces = &listed(&core, &ken, &page_id, false).threads[0].comments[0].paragraphs[0];
        assert_eq!(pieces[1], Piece::Mention { person_id: "member-ken".into(), name: Some("Ken".into()) });
        assert_eq!(pieces[3], Piece::PageLink { page_id: salaries.clone(), title: None });

        let refused = |text: &str| {
            add_comment(&core, &grace, NewComment { page_id: page_id.clone(), text: text.into(), thread_id: None, ..NewComment::default() }).unwrap_err().message().to_string()
        };
        let not_running_text = "A Comment holds running text in paragraphs, with links and Mentions. Leave out headings, lists, quotes, tables, code blocks, images and Attachments.";
        assert_eq!(refused("  \n "), "Write the text of the Comment.");
        assert_eq!(refused(&"a".repeat(10_001)), "Keep a Comment to at most 10000 characters.");
        for text in ["# Heading", "- one\n- two", "> quoted", "![logo](https://example.org/a.png)", "[file](/api/attachments/a1)", "| a |\n|---|\n| b |"] {
            assert_eq!(refused(text), not_running_text, "{text}");
        }
        assert_eq!(texts(&core, &grace, &page_id).len(), 1);
    }

    #[test]
    fn comments_stay_with_their_page_through_the_trash_and_a_move_and_go_with_it_for_good() {
        let Engineering { core, grace, page_id, .. } = engineering();
        replace_page(&core, &grace, NewContent { page_id: page_id.clone(), markdown: "Run the script.".into() }).unwrap();
        comment(&core, &grace, &page_id, "Which script?");
        let markdown = || get_page_markdown(&core, &grace, OfPage { page_id: page_id.clone() }).unwrap().output.markdown;
        let versions = || list_versions(&core, &grace, VersionsOfPage { page_id: page_id.clone() }).unwrap().output.versions.len();
        assert_eq!((markdown(), versions()), ("Run the script.\n".to_string(), 1), "a Comment is no content");

        move_to_trash(&core, &grace, EntryId { id: page_id.clone() }).unwrap();
        restore_from_trash(&core, &grace, EntryId { id: page_id.clone() }).unwrap();
        let operations = area(&core, &grace, "Operations");
        let to = Place { area_id: operations, parent_id: None, before_id: None };
        move_entry(&core, &grace, MoveEntry { id: page_id.clone(), to }).unwrap();
        assert_eq!(texts(&core, &grace, &page_id), [["Which script?"]]);

        move_to_trash(&core, &grace, EntryId { id: page_id.clone() }).unwrap();
        delete_from_trash(&core, &grace, EntryId { id: page_id.clone() }).unwrap();
        let left: i64 = core
            .db()
            .query_row("SELECT (SELECT count(*) FROM comment_threads) + (SELECT count(*) FROM comments)", [], |row| row.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_deactivated_members_comments_stay_with_their_name() {
        let Engineering { core, grace, page_id, .. } = engineering();
        let ken = member(&core, "Ken", false);
        crate::ops::testing::give_role(&core, &listed_area(&core, &grace, &page_id), &ken, Role::Read);
        comment(&core, &ken, &page_id, "Done.");
        let ada = member(&core, "Ada", true);
        crate::ops::members::deactivate_member(&core, &ada, crate::ops::members::MemberId { id: "member-ken".into() }).unwrap();

        let author = listed(&core, &grace, &page_id, false).threads[0].comments[0].author.clone();
        assert_eq!(author, Some(Author::Member { id: "member-ken".into(), name: "Ken".into() }));
    }

    fn listed_area(core: &Core, reader: &Principal, page_id: &str) -> String {
        crate::ops::tree::get_page(core, reader, crate::ops::tree::PageId { id: page_id.into() }).unwrap().output.area.id
    }

    #[test]
    fn people_with_the_page_open_are_told_whenever_its_comments_change() {
        let Engineering { core, grace, page_id, .. } = engineering();
        let mut frames = core.live().open(&page_id).unwrap().frames.subscribe();

        let started = comment(&core, &grace, &page_id, "Check.");
        resolve_thread(&core, &grace, of_page(&page_id, &started.id)).unwrap();
        reopen_thread(&core, &grace, of_page(&page_id, &started.id)).unwrap();
        delete_comment(&core, &grace, deleting(&page_id, &started.comments[0].id)).unwrap();

        let mut told = 0;
        while let Ok((from, frame)) = frames.try_recv() {
            assert_eq!((from, frame), (crate::live::FROM_TURTLE, vec![crate::live::FRAME_COMMENTS]));
            told += 1;
        }
        assert_eq!(told, 4);
    }

    #[test]
    fn a_mention_mails_the_person_in_their_language_and_a_reply_mails_the_earlier_writers() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let Engineering { core, grace, area_id, page_id } = with_core(core);
        let (ken, ada) = (member(&core, "Ken", false), member(&core, "Ada", false));
        member(&core, "Linus", false);
        give_role(&core, &area_id, &ken, Role::Read);
        give_role(&core, &area_id, &ada, Role::Read);
        core.db().execute("UPDATE members SET language = 'de' WHERE id = 'member-ken'", []).unwrap();

        // Ken is mentioned, Linus cannot read the Page, Grace wrote it.
        let started = comment(
            &core,
            &grace,
            &page_id,
            "[@Ken](turtle:member/member-ken), [@Linus](turtle:member/member-linus) and [@Grace](turtle:member/member-grace): check step 3.",
        );
        let mails = mailer.sent();
        assert_eq!(mails.len(), 1);
        assert_eq!(mails[0].to, "member-ken@example.org");
        assert_eq!(mails[0].subject, "Grace hat Deploy kommentiert");
        assert_eq!(
            mails[0].body,
            format!(
                "Grace hat Deploy auf Turtle kommentiert:\n\n@Ken, @Linus and @Grace: check step 3.\n\nDer Kommentar auf der Seite:\nhttps://turtle.example.org/p/{page_id}#comment-{}\n\nKeine E-Mails zu Kommentaren mehr? Schalten Sie sie unter Einstellungen, Benachrichtigungen aus:\nhttps://turtle.example.org/settings/you/notifications\n",
                started.comments[0].id
            )
        );

        // A reply mails who wrote before, and whom it mentions, once each; not its author.
        reply(&core, &ken, &page_id, &started.id, "Done.").unwrap();
        reply(&core, &ada, &page_id, &started.id, "Thanks [@Ken](turtle:member/member-ken).").unwrap();
        let mails = mailer.sent();
        let to: Vec<&str> = mails[1..].iter().map(|mail| mail.to.as_str()).collect();
        assert_eq!(to, ["member-grace@example.org", "member-ken@example.org", "member-grace@example.org"]);
        assert_eq!(mails[3].subject, "Ada commented on Deploy");
        assert!(mails[3].body.contains("\n\nThanks @Ken.\n\n"), "{}", mails[3].body);

        // An Agent says that it is one.
        let claude = through_token(&core, &ada, "Claude", false);
        reply(&core, &claude, &page_id, &started.id, "Summed up.").unwrap();
        let mails = mailer.sent();
        let last: Vec<(&str, &str)> = mails[4..].iter().map(|mail| (mail.to.as_str(), mail.subject.as_str())).collect();
        assert_eq!(
            last,
            [
                ("member-grace@example.org", "Claude, an Agent acting for Ada commented on Deploy"),
                ("member-ken@example.org", "Claude, ein Agent für Ada hat Deploy kommentiert"),
            ],
            "not to Ada, for whom Claude acts"
        );
    }

    #[test]
    fn without_mail_commenting_works_and_a_broken_mail_server_fails_nothing() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);
        comment(&core, &grace, &page_id, "Ask [@Ken](turtle:member/member-ken).");

        let (core, mailer) = fresh_with_mail(FakeMailer::broken());
        let Engineering { core, grace, area_id, page_id } = with_core(core);
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);
        comment(&core, &grace, &page_id, "Ask [@Ken](turtle:member/member-ken).");
        assert_eq!(mailer.sent().len(), 1);
        assert_eq!(texts(&core, &grace, &page_id).len(), 1);
    }

    #[test]
    fn mail_about_a_comment_is_sent_after_commenting_has_answered() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let core = core.shared();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let page_id = page(&core, &grace, &area_id, "Deploy");
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);

        comment(&core, &grace, &page_id, "Ask [@Ken](turtle:member/member-ken).");

        assert_eq!(mailer.wait_for(1)[0].to, "member-ken@example.org");
    }

    #[test]
    fn someone_who_turned_mails_about_comments_off_is_mailed_nothing_and_still_finds_the_thread_waiting() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let Engineering { core, grace, area_id, page_id } = with_core(core);
        let (ken, ada) = (member(&core, "Ken", false), member(&core, "Ada", false));
        give_role(&core, &area_id, &ken, Role::Read);
        give_role(&core, &area_id, &ada, Role::Read);
        let mails = |on: bool| accounts::CommentMailsChoice { comment_mails: on };
        let to = |from: usize| -> Vec<String> { mailer.sent()[from..].iter().map(|mail| mail.to.clone()).collect() };

        // Off: neither a Mention nor a reply in a Thread Ken wrote in mails him.
        accounts::set_comment_mails(&core, &ken, mails(false)).unwrap();
        let started = comment(&core, &grace, &page_id, "[@Ken](turtle:member/member-ken), check step 3.");
        assert_eq!(to(0), Vec::<String>::new());
        assert_eq!(waiting(&core, &ken).len(), 1, "the Thread waits for Ken all the same");
        reply(&core, &ken, &page_id, &started.id, "Done.").unwrap();
        assert_eq!(to(0), ["member-grace@example.org"]);
        reply(&core, &ada, &page_id, &started.id, "Thanks.").unwrap();
        assert_eq!(to(1), ["member-grace@example.org"], "not to Ken, who wrote earlier in the Thread");
        assert_eq!(waiting(&core, &ken), [("Deploy".to_string(), "Thanks.".to_string())]);

        // On again: both kinds of mail reach him.
        accounts::set_comment_mails(&core, &ken, mails(true)).unwrap();
        reply(&core, &ada, &page_id, &started.id, "One more thing.").unwrap();
        assert_eq!(to(2), ["member-grace@example.org", "member-ken@example.org"]);
        comment(&core, &grace, &page_id, "[@Ken](turtle:member/member-ken), and step 4.");
        assert_eq!(to(4), ["member-ken@example.org"]);

        // Every mail about a Comment ends saying where to turn these mails off.
        let last = mailer.sent().pop().unwrap();
        assert!(
            last.body.ends_with(
                "\n\nTo get no more mails about Comments, turn them off under Settings, Notifications:\nhttps://turtle.example.org/settings/you/notifications\n"
            ),
            "{}",
            last.body
        );
    }

    fn waiting(core: &Core, person: &Principal) -> Vec<(String, String)> {
        list_waiting_threads(core, person, Nothing {})
            .unwrap()
            .output
            .threads
            .into_iter()
            .map(|waiting| (waiting.page_title, waiting.comment.markdown.trim_end().to_string()))
            .collect()
    }

    #[test]
    fn the_start_screen_lists_threads_that_mention_someone_or_answer_them_until_resolved_or_replied() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);
        let rollback = page(&core, &grace, &area_id, "Rollback");

        let mentioning = comment(&core, &grace, &page_id, "[@Ken](turtle:member/member-ken), check step 3.");
        core.advance(10);
        let asked = comment(&core, &ken, &rollback, "Is this current?");
        assert_eq!(waiting(&core, &ken), [("Deploy".to_string(), "[@Ken](turtle:member/member-ken), check step 3.".to_string())]);
        assert!(waiting(&core, &grace).is_empty(), "nobody mentions Grace or answers her");

        core.advance(10);
        reply(&core, &grace, &rollback, &asked.id, "Yes.").unwrap();
        assert_eq!(
            waiting(&core, &ken),
            [("Rollback".to_string(), "Yes.".to_string()), ("Deploy".to_string(), "[@Ken](turtle:member/member-ken), check step 3.".to_string())]
        );
        assert!(waiting(&core, &grace).is_empty(), "Grace answered last");

        resolve_thread(&core, &ken, of_page(&page_id, &mentioning.id)).unwrap_err();
        resolve_thread(&core, &grace, of_page(&page_id, &mentioning.id)).unwrap();
        core.advance(10);
        reply(&core, &ken, &rollback, &asked.id, "Thanks.").unwrap();
        assert!(waiting(&core, &ken).is_empty(), "resolved, and answered");
        assert_eq!(waiting(&core, &grace), [("Rollback".to_string(), "Thanks.".to_string())]);

        crate::ops::testing::take_role(&core, &area_id, &ken);
        reopen_thread(&core, &grace, of_page(&page_id, &mentioning.id)).unwrap();
        assert!(waiting(&core, &ken).is_empty(), "not on a Page Ken can no longer read");
    }

    fn editing(page_id: &str, comment_id: &str, text: &str) -> EditedComment {
        EditedComment { page_id: page_id.into(), comment_id: comment_id.into(), text: text.into() }
    }

    #[test]
    fn only_its_author_edits_a_comment_also_through_a_token_and_it_shows_when_it_was_edited() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let (ken, linus) = (member(&core, "Ken", false), member(&core, "Linus", false));
        give_role(&core, &area_id, &ken, Role::Read);
        let reviewer = agent(&core, &area_id, "Reviewer", Role::Read);
        let started = comment(&core, &ken, &page_id, "Is step 3 rihgt?");
        let written_at = started.comments[0].written_at;
        let ids = [
            started.comments[0].id.clone(),
            reply(&core, &grace, &page_id, &started.id, "Yes.").unwrap().comments[1].id.clone(),
            reply(&core, &reviewer, &page_id, &started.id, "It names an old host.").unwrap().comments[2].id.clone(),
        ];
        assert_eq!((started.comments[0].edited_at, started.comments[0].may_edit), (None, true));

        // An Admin of the Page may delete Ken's Comment, but not edit it.
        let refused = edit_comment(&core, &grace, editing(&page_id, &ids[0], "Mine now.")).unwrap_err();
        assert_eq!((refused.kind(), refused.message()), ("not_permitted", "Only whoever wrote the Comment can edit it."));
        let refused = edit_comment(&core, &reviewer, editing(&page_id, &ids[0], "Mine now.")).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        let refused = edit_comment(&core, &linus, editing(&page_id, &ids[0], "Mine now.")).unwrap_err();
        assert_eq!((refused.kind(), refused.message()), ("not_found", "There is no such Page."));
        let reading = through_token(&core, &ken, "Reader", true);
        let refused = catalogue()
            .call(&core, &reading, "edit_comment", json!({"page_id": page_id, "comment_id": ids[0], "text": "Read-only."}))
            .unwrap_err();
        assert_eq!(refused.message(), "This Token is read-only, so it cannot change anything.");
        let offered = |reader: &Principal| -> Vec<bool> {
            listed(&core, reader, &page_id, false).threads[0].comments.iter().map(|comment| comment.may_edit).collect()
        };
        assert_eq!(offered(&grace), [false, true, false]);
        assert_eq!(offered(&ken), [true, false, false]);
        assert_eq!(offered(&reviewer), [false, false, true]);
        assert_eq!(offered(&reading), [false, false, false]);
        assert_eq!(texts(&core, &grace, &page_id), [["Is step 3 rihgt?", "Yes.", "It names an old host."]]);

        // The text is checked like a new Comment's.
        let refused = edit_comment(&core, &ken, editing(&page_id, &ids[0], " \n ")).unwrap_err();
        assert_eq!((refused.kind(), refused.message()), ("invalid_input", "Write the text of the Comment."));
        let refused = edit_comment(&core, &ken, editing(&page_id, &ids[0], "# Heading")).unwrap_err();
        assert_eq!(refused.kind(), "invalid_input");
        // The same text again is no edit.
        let same = edit_comment(&core, &ken, editing(&page_id, &ids[0], "Is step 3 rihgt?\n")).unwrap().output;
        assert_eq!(same.comments[0].edited_at, None);

        core.advance(60);
        let edited = edit_comment(&core, &ken, editing(&page_id, &ids[0], "Is step 3 **right**?")).unwrap().output;
        assert_eq!(edited.id, started.id);
        assert_eq!((edited.comments[0].written_at, edited.comments[0].edited_at), (written_at, Some(written_at + 60)));
        assert_eq!(
            edited.comments[0].author,
            Some(Author::Member { id: "member-ken".into(), name: "Ken".into() })
        );
        // The Comment keeps its place, ahead of the replies written before the edit.
        assert_eq!(texts(&core, &grace, &page_id), [["Is step 3 **right**?", "Yes.", "It names an old host."]]);

        // Ken's Agent acts for him; a standalone Agent edits its own.
        let claude = through_token(&core, &ken, "Claude", false);
        catalogue()
            .call(&core, &claude, "edit_comment", json!({"page_id": page_id, "comment_id": ids[0], "text": "Is step 3 right?"}))
            .unwrap();
        edit_comment(&core, &reviewer, editing(&page_id, &ids[2], "It names the old host.")).unwrap();
        assert_eq!(texts(&core, &grace, &page_id), [["Is step 3 right?", "Yes.", "It names the old host."]]);

        // Not a Comment of another Page, one that never was, or a deleted one.
        let other = page(&core, &grace, &area_id, "Rollback");
        for (page_id, comment_id) in [(&other, &ids[0]), (&page_id, &"no-such-comment".to_string())] {
            let refused = edit_comment(&core, &ken, editing(page_id, comment_id, "Hello")).unwrap_err();
            assert_eq!((refused.kind(), refused.message()), ("not_found", "There is no such Comment on this Page."));
        }
        delete_comment(&core, &ken, deleting(&page_id, &ids[0])).unwrap();
        assert_eq!(texts(&core, &grace, &page_id), [["(deleted)", "Yes.", "It names the old host."]]);
        let refused = edit_comment(&core, &ken, editing(&page_id, &ids[0], "Back again.")).unwrap_err();
        assert_eq!((refused.kind(), refused.message()), ("not_found", "There is no such Comment on this Page."));
        let deleted = &listed(&core, &ken, &page_id, false).threads[0].comments[0];
        assert_eq!((deleted.edited_at, deleted.may_edit), (None, false));
    }

    #[test]
    fn a_comment_near_the_limit_is_edited_as_it_is_shown_with_its_link_texts() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let long = page(&core, &grace, &area_id, &"Runbook ".repeat(20));
        let started = comment(&core, &grace, &page_id, &format!("{} see [](turtle:{long}).", "a".repeat(9_900)));
        // As the edit field holds it: the link with the Page's title, past the limit.
        let shown = started.comments[0].markdown.trim_end().to_string();
        assert!(shown.chars().count() > MAX_COMMENT_LENGTH);
        let edited = edit_comment(&core, &grace, editing(&page_id, &started.comments[0].id, &format!("{shown} Done."))).unwrap().output;
        assert!(edited.comments[0].edited_at.is_some());
    }

    #[test]
    fn editing_a_comment_keeps_a_resolved_thread_resolved_and_tells_whoever_has_the_page_open() {
        let Engineering { core, grace, page_id, .. } = engineering();
        let started = comment(&core, &grace, &page_id, "Chekc the hosts.");
        let resolved_at = resolve_thread(&core, &grace, of_page(&page_id, &started.id)).unwrap().output.resolved_at;
        assert!(resolved_at.is_some());
        let mut frames = core.live().open(&page_id).unwrap().frames.subscribe();

        core.advance(60);
        let edited = edit_comment(&core, &grace, editing(&page_id, &started.comments[0].id, "Check the hosts.")).unwrap().output;

        assert_eq!(edited.resolved_at, resolved_at);
        let seen = listed(&core, &grace, &page_id, false);
        assert_eq!((seen.threads.len(), seen.resolved_left_out), (0, 1));
        assert_eq!(frames.try_recv().unwrap(), (crate::live::FROM_TURTLE, vec![crate::live::FRAME_COMMENTS]));
        assert!(frames.try_recv().is_err());
    }

    #[test]
    fn an_edit_mails_only_whom_it_mentions_newly_and_a_thread_waits_for_whom_the_comment_mentions_now() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let Engineering { core, grace, area_id, page_id } = with_core(core);
        let (ken, ada, linus) = (member(&core, "Ken", false), member(&core, "Ada", false), member(&core, "Linus", false));
        for person in [&ken, &ada] {
            give_role(&core, &area_id, person, Role::Read);
        }
        let started = comment(&core, &ada, &page_id, "Is step 3 right?");
        let answer = reply(&core, &grace, &page_id, &started.id, "[@Ken](turtle:member/member-ken) knows.").unwrap();
        let answer_id = answer.comments[1].id.clone();
        let to = |from: usize| -> Vec<String> { mailer.sent()[from..].iter().map(|mail| mail.to.clone()).collect() };
        assert_eq!(to(0), ["member-ken@example.org", "member-ada@example.org"]);
        assert_eq!(waiting(&core, &ken).len(), 1);

        // Ken was mentioned before and Ada wrote earlier in the Thread: neither is mailed again.
        edit_comment(&core, &grace, editing(&page_id, &answer_id, "[@Ken](turtle:member/member-ken) knows best.")).unwrap();
        assert_eq!(to(2), Vec::<String>::new());

        // Ada is mentioned only now; Linus cannot read the Page and Grace wrote the Comment.
        let text = "[@Ada](turtle:member/member-ada), [@Linus](turtle:member/member-linus) or [@Grace](turtle:member/member-grace) know.";
        edit_comment(&core, &grace, editing(&page_id, &answer_id, text)).unwrap();
        let mails = mailer.sent();
        assert_eq!(to(2), ["member-ada@example.org"]);
        assert_eq!(mails[2].subject, "Grace commented on Deploy");
        assert!(mails[2].body.contains("\n\n@Ada, @Linus or @Grace know.\n\n"), "{}", mails[2].body);
        assert!(mails[2].body.contains(&format!("/p/{page_id}#comment-{answer_id}")), "{}", mails[2].body);
        assert!(waiting(&core, &ken).is_empty(), "the Mention of Ken is gone");
        assert!(waiting(&core, &linus).is_empty());

        // A Mention that comes back is new again.
        edit_comment(&core, &grace, editing(&page_id, &answer_id, "[@Ken](turtle:member/member-ken) knows.")).unwrap();
        assert_eq!(to(3), ["member-ken@example.org"]);
        assert_eq!(waiting(&core, &ken), [("Deploy".to_string(), "[@Ken](turtle:member/member-ken) knows.".to_string())]);
    }

    /// The Page holds this Markdown, written by Grace.
    fn written(core: &Core, grace: &Principal, page_id: &str, markdown: &str) {
        replace_page(core, grace, NewContent { page_id: page_id.into(), markdown: markdown.into() }).unwrap();
    }

    /// A Thread about the passage `quote`, started by a Comment saying `text`.
    fn on_passage_saying(core: &Core, by: &Principal, page_id: &str, quote: &str, text: &str) -> Result<Thread, OpError> {
        let input = NewComment { page_id: page_id.into(), text: text.into(), quote: Some(quote.into()), ..NewComment::default() };
        add_comment(core, by, input).map(|thread| thread.output)
    }

    fn on_passage(core: &Core, by: &Principal, page_id: &str, quote: &str, section: Option<&str>) -> Result<Thread, OpError> {
        let input = NewComment {
            page_id: page_id.into(),
            text: "About this.".into(),
            quote: Some(quote.into()),
            section: section.map(Into::into),
            ..NewComment::default()
        };
        add_comment(core, by, input).map(|thread| thread.output)
    }

    /// A passage longer than a mail or the start screen shows: 30 words of
    /// nine letters, 299 characters. Twenty of them and the spaces between
    /// are 199 characters; the next word would end at 209.
    fn long_passage() -> (String, String) {
        let words = |count: usize| vec!["abcdefghi"; count].join(" ");
        (words(30), format!("{}\u{2026}", words(20)))
    }

    #[test]
    fn a_mail_about_a_comment_on_a_passage_quotes_the_passage_ahead_of_it_and_a_long_one_in_part() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let Engineering { core, grace, area_id, page_id } = with_core(core);
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);
        let (long, shown) = long_passage();
        written(&core, &grace, &page_id, &format!("Run the rollback step\n\nbefore noon.\n\n{long}"));
        let bodies = || mailer.sent().into_iter().map(|mail| (mail.to, mail.body)).collect::<Vec<_>>();
        let body = |passage: &str, text: &str, comment_id: &str| {
            format!(
                "{passage}{text}\n\nSee the Comment on the Page:\nhttps://turtle.example.org/p/{page_id}#comment-{comment_id}\n\nTo get no more mails about Comments, turn them off under Settings, Notifications:\nhttps://turtle.example.org/settings/you/notifications\n"
            )
        };

        // A short passage is quoted whole, on one line though it runs across two paragraphs.
        let short = on_passage_saying(&core, &grace, &page_id, "rollback step\n\nbefore", "[@Ken](turtle:member/member-ken), is this right?").unwrap();
        // A reply is about the same passage.
        reply(&core, &ken, &page_id, &short.id, "It is.").unwrap();
        // A long one is cut at the end of a word.
        let started = on_passage_saying(&core, &grace, &page_id, &long, "[@Ken](turtle:member/member-ken), too long.").unwrap();
        // A Thread about the whole Page is mailed as it was.
        let whole = comment(&core, &grace, &page_id, "[@Ken](turtle:member/member-ken), all good.");

        assert_eq!(
            bodies(),
            [
                (
                    "member-ken@example.org".to_string(),
                    body("Grace commented on Deploy on Turtle:\n\n> rollback step before\n\n", "@Ken, is this right?", &short.comments[0].id)
                ),
                (
                    "member-grace@example.org".to_string(),
                    body("Ken commented on Deploy on Turtle:\n\n> rollback step before\n\n", "It is.", &reply_id(&core, &grace, &page_id, &short.id))
                ),
                (
                    "member-ken@example.org".to_string(),
                    body(&format!("Grace commented on Deploy on Turtle:\n\n> {shown}\n\n"), "@Ken, too long.", &started.comments[0].id)
                ),
                ("member-ken@example.org".to_string(), body("Grace commented on Deploy on Turtle:\n\n", "@Ken, all good.", &whole.comments[0].id)),
            ]
        );
    }

    #[test]
    fn the_start_screen_gives_the_passage_a_waiting_thread_is_about_and_a_long_one_in_part() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);
        let (long, shown) = long_passage();
        written(&core, &grace, &page_id, &format!("Run the rollback step\n\nbefore noon.\n\n{long}"));

        on_passage_saying(&core, &grace, &page_id, "rollback step\n\nbefore", "[@Ken](turtle:member/member-ken), is this right?").unwrap();
        core.advance(10);
        on_passage_saying(&core, &grace, &page_id, &long, "[@Ken](turtle:member/member-ken), too long.").unwrap();
        core.advance(10);
        comment(&core, &grace, &page_id, "[@Ken](turtle:member/member-ken), all good.");
        // The passage goes from the Page; the Thread still waits, about what it quoted.
        written(&core, &grace, &page_id, "Rewritten.");

        let quotes: Vec<Option<String>> =
            list_waiting_threads(&core, &ken, Nothing {}).unwrap().output.threads.into_iter().map(|waiting| waiting.quote).collect();
        assert_eq!(quotes, [None, Some(shown), Some("rollback step before".to_string())]);
    }

    /// The newest Comment of a Thread.
    fn reply_id(core: &Core, reader: &Principal, page_id: &str, thread_id: &str) -> String {
        let threads = listed(core, reader, page_id, true).threads;
        threads.iter().find(|thread| thread.id == thread_id).unwrap().comments.last().unwrap().id.clone()
    }

    /// Each Thread's quote and whether its passage is in the Page, as `reader` lists them.
    fn passages(core: &Core, reader: &Principal, page_id: &str) -> Vec<Option<(String, bool)>> {
        listed(core, reader, page_id, true)
            .threads
            .into_iter()
            .map(|thread| thread.passage.map(|passage| (passage.quote, passage.in_page)))
            .collect()
    }

    /// The text a Thread's passage holds in the Page now.
    fn passage_now(core: &Core, page_id: &str, thread: &Thread) -> Option<String> {
        let anchor = &thread.passage.as_ref().unwrap().anchor;
        let anchor = crate::passage::Anchor::decode(&BASE64.decode(&anchor.start).unwrap(), &BASE64.decode(&anchor.end).unwrap()).unwrap();
        crate::passage::text(&core.live().open(page_id).unwrap().doc, &anchor)
    }

    const RUNBOOK: &str = "# Deploy\n\nRun the **rollback** step first.\n\n## Notes\n\nRun it twice.\n";

    #[test]
    fn someone_with_only_read_comments_on_a_passage_and_the_page_is_not_changed() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        written(&core, &grace, &page_id, RUNBOOK);
        let ken = member(&core, "Ken", false);
        give_role(&core, &area_id, &ken, Role::Read);
        let versions = || list_versions(&core, &grace, VersionsOfPage { page_id: page_id.clone() }).unwrap().output.versions.len();
        let markdown = || get_page_markdown(&core, &grace, OfPage { page_id: page_id.clone() }).unwrap().output.markdown;
        let before = (versions(), markdown());

        let started = on_passage(&core, &ken, &page_id, "rollback step", None).unwrap();
        comment(&core, &ken, &page_id, "And in general?");

        assert_eq!(started.passage.as_ref().map(|passage| passage.in_page), Some(true));
        assert_eq!(passages(&core, &grace, &page_id), [Some(("rollback step".into(), true)), None]);
        assert_eq!(passage_now(&core, &page_id, &started).as_deref(), Some("rollback step"));
        assert_eq!((versions(), markdown()), before);
        // A Thread about a passage is a Thread like any other.
        reply(&core, &grace, &page_id, &started.id, "Yes, first.").unwrap();
        resolve_thread(&core, &ken, of_page(&page_id, &started.id)).unwrap();
        assert_eq!(texts(&core, &ken, &page_id)[0], ["About this.", "Yes, first."]);
    }

    #[test]
    fn a_quote_that_is_missing_or_occurs_more_than_once_is_refused_saying_what_to_send_instead() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        written(&core, &grace, &page_id, RUNBOOK);
        let reviewer = agent(&core, &area_id, "Reviewer", Role::Read);
        let refused = |quote: &str, section: Option<&str>| on_passage(&core, &reviewer, &page_id, quote, section).unwrap_err().message().to_string();

        assert_eq!(
            refused("Run", None),
            "The Page says \u{201c}Run\u{201d} 2 times. Give the Section it is in, or quote more of the text around it."
        );
        assert_eq!(
            refused("rollback **step**", None),
            "The Page does not say \u{201c}rollback **step**\u{201d}. Quote the passage exactly as it reads, without Markdown formatting. A Mention, a Page link or a Status inside a passage is not part of its quote: quote the text before or after it."
        );
        assert_eq!(
            refused("first", Some("Notes")),
            "The Section \u{201c}Notes\u{201d} does not say \u{201c}first\u{201d}. Quote the passage exactly as it reads, without Markdown formatting, and give the Section it is in. A Mention, a Page link or a Status inside a passage is not part of its quote: quote the text before or after it."
        );
        // The Section Deploy holds its subsection Notes.
        assert_eq!(refused("Run", Some("Deploy")), "The Section \u{201c}Deploy\u{201d} says \u{201c}Run\u{201d} 2 times. Quote more of the text around it.");
        assert_eq!(refused("Run", Some("Gone")), "No Section is headed \u{201c}Gone\u{201d}. The headings are: \u{201c}Deploy\u{201d}, \u{201c}Notes\u{201d}.");

        let started = on_passage(&core, &reviewer, &page_id, "Run", Some("Notes")).unwrap();
        assert_eq!(passage_now(&core, &page_id, &started).as_deref(), Some("Run"));
        let more = on_passage(&core, &reviewer, &page_id, "Run it", None).unwrap();
        assert_eq!(passage_now(&core, &page_id, &more).as_deref(), Some("Run it"));

        let replying = NewComment {
            page_id: page_id.clone(),
            text: "Also.".into(),
            thread_id: Some(started.id.clone()),
            quote: Some("twice".into()),
            ..NewComment::default()
        };
        assert_eq!(
            add_comment(&core, &reviewer, replying).unwrap_err().message(),
            "A reply is about what its Thread is about. Leave out the quote, or start a Thread of its own."
        );
    }

    #[test]
    fn a_passage_stays_on_its_text_while_an_agent_edits_the_section_around_it() {
        let Engineering { core, grace, page_id, .. } = engineering();
        written(&core, &grace, &page_id, RUNBOOK);
        let started = on_passage(&core, &grace, &page_id, "rollback step", None).unwrap();
        let claude = through_token(&core, &grace, "Claude", false);
        let section = crate::ops::content::NewSection {
            page_id: page_id.clone(),
            heading: "Deploy".into(),
            occurrence: None,
            markdown: "# Deploy\n\nFirst of all, run the **rollback** step quickly first.\n\n## Notes\n\nRun it twice.".into(),
        };
        crate::ops::content::replace_section(&core, &claude, section).unwrap();
        assert_eq!(passage_now(&core, &page_id, &started).as_deref(), Some("rollback step"));
    }

    #[test]
    fn a_passage_deleted_or_lost_by_restoring_a_version_keeps_its_thread_with_the_text_it_quoted() {
        let Engineering { core, grace, page_id, .. } = engineering();
        written(&core, &grace, &page_id, "Deploy.");
        core.advance(1000);
        written(&core, &grace, &page_id, "Deploy on Monday.\n\nCheck the backups.");
        core.advance(1000);
        on_passage(&core, &grace, &page_id, "on Monday", None).unwrap();
        on_passage(&core, &grace, &page_id, "the backups", None).unwrap();

        written(&core, &grace, &page_id, "Deploy.\n\nCheck the backups.");
        assert_eq!(passages(&core, &grace, &page_id), [Some(("on Monday".into(), false)), Some(("the backups".into(), true))]);

        let restore = crate::ops::versions::VersionOfPage { page_id: page_id.clone(), number: 1 };
        crate::ops::versions::restore_version(&core, &grace, restore).unwrap();
        assert_eq!(passages(&core, &grace, &page_id), [Some(("on Monday".into(), false)), Some(("the backups".into(), false))]);
        assert_eq!(texts(&core, &grace, &page_id).len(), 2);
    }

    #[test]
    fn a_passage_of_a_word_that_stands_several_times_keeps_its_place_when_its_paragraph_is_split_and_joined_in_the_editor() {
        use yrs::updates::decoder::Decode;
        use yrs::{GetString, ReadTxn, Text, Transact, XmlElementPrelim, XmlFragment, XmlOut, XmlTextPrelim};
        let Engineering { core, grace, page_id, .. } = engineering();
        written(&core, &grace, &page_id, "Run it now. Then Run it again. And Run it later.");
        let open = core.live().open(&page_id).unwrap();
        // The positions of the second "Run", as the Page says it now.
        let second = || {
            let (start, end) = crate::passage::find(&open.doc, "Run").1.remove(1).anchor.encode();
            Anchor { start: BASE64.encode(start), end: BASE64.encode(end) }
        };
        let selected = NewComment { page_id: page_id.clone(), text: "Twice?".into(), quote: Some("Run".into()), anchor: Some(second()), ..NewComment::default() };
        add_comment(&core, &grace, selected).unwrap();
        // The Thread's passage as listed: whether it is in the Page, and where.
        let passage = || {
            let passage = listed(&core, &grace, &page_id, false).threads.remove(0).passage.unwrap();
            assert_eq!(passage.quote, "Run");
            (passage.in_page, passage.anchor.start, passage.anchor.end)
        };
        let at_second = || {
            let Anchor { start, end } = second();
            (true, start, end)
        };
        assert_eq!(passage(), at_second());

        // An editor with the Page open, and what it sends as its text changes.
        let editor = yrs::Doc::new();
        let state = open.doc.transact().encode_state_as_update_v1(&Default::default());
        editor.transact_mut().apply_update(yrs::Update::decode_v1(&state).unwrap()).unwrap();
        let fragment = editor.get_or_insert_xml_fragment("default");
        let text_of = |block: u32| {
            let txn = editor.transact();
            let Some(XmlOut::Element(paragraph)) = fragment.get(&txn, block) else { panic!("no paragraph") };
            let Some(XmlOut::Text(text)) = paragraph.get(&txn, 0) else { panic!("no text") };
            text
        };
        let send = || {
            let update = editor.transact().encode_state_as_update_v1(&open.doc.transact().state_vector());
            // As the editing connection does: the update is passed on first, then the editors are told.
            if core.live().apply(&open, &update, &crate::live::Author::member(&id_of(&grace))).unwrap() {
                core.live().passages_moved(&open);
            }
        };
        let mut frames = open.frames.subscribe();
        let mut told_to_fetch_comments = || std::iter::from_fn(|| frames.try_recv().ok()).filter(|(_, frame)| frame == &[crate::live::FRAME_COMMENTS]).count();

        // Enter before "Then": the editor moves the rest into a new paragraph, made of new text.
        {
            let text = text_of(0);
            let mut txn = editor.transact_mut();
            text.remove_range(&mut txn, 12, 36);
            let moved = fragment.insert(&mut txn, 1, XmlElementPrelim::empty("paragraph"));
            moved.insert(&mut txn, 0, XmlTextPrelim::new("Then Run it again. And Run it later."));
        }
        send();
        assert_eq!(passage(), at_second());
        assert_eq!(told_to_fetch_comments(), 1, "the editors fetch the new positions");

        // The new positions are stored with the content, so they are there when the Page is opened anew.
        let stored = || -> (Vec<u8>, Vec<u8>) {
            core.db().query_row("SELECT passage_start, passage_end FROM comment_threads", [], |row| Ok((row.get(0)?, row.get(1)?))).unwrap()
        };
        assert_ne!(BASE64.encode(stored().0), second().start);
        core.save_changed_pages().unwrap();
        assert_eq!((BASE64.encode(stored().0), BASE64.encode(stored().1)), (second().start, second().end));

        // Backspace at the start of the new paragraph: its text is made anew at the end of the one before.
        {
            let (before, joined) = (text_of(0), text_of(1));
            let mut txn = editor.transact_mut();
            let words = joined.get_string(&txn);
            before.insert(&mut txn, 12, &words);
            fragment.remove_range(&mut txn, 1, 1);
        }
        send();
        assert_eq!(passage(), at_second());

        // Deleted with the sentence it is in, it is no longer in the Page, though "Run" still stands twice.
        text_of(0).remove_range(&mut editor.transact_mut(), 12, 19);
        send();
        assert_eq!(get_page_markdown(&core, &grace, OfPage { page_id: page_id.clone() }).unwrap().output.markdown, "Run it now. And Run it later.\n");
        assert!(!passage().0);
    }

    #[test]
    fn the_editor_sends_where_the_passage_is_beside_its_quote() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let area_of = |_: &Core, _: &Principal, _: &str| area_id.clone();
        written(&core, &grace, &page_id, RUNBOOK);
        let (_, found) = crate::passage::find(&core.live().open(&page_id).unwrap().doc, "it twice");
        let (start, end) = found[0].anchor.encode();
        let from_editor = |start: String, quote: &str| NewComment {
            page_id: page_id.clone(),
            text: "Why twice?".into(),
            quote: Some(quote.into()),
            anchor: Some(Anchor { start, end: BASE64.encode(&end) }),
            ..NewComment::default()
        };

        let started = add_comment(&core, &grace, from_editor(BASE64.encode(&start), "it twice")).unwrap().output;
        assert_eq!(passage_now(&core, &page_id, &started).as_deref(), Some("it twice"));
        let refused = add_comment(&core, &grace, from_editor("bm9uc2Vuc2U=".into(), "it twice")).unwrap_err();
        assert_eq!(refused.message(), "Select the passage again.");
        let without_quote = NewComment { quote: None, ..from_editor(BASE64.encode(&start), "") };
        assert_eq!(add_comment(&core, &grace, without_quote).unwrap_err().message(), "Give the quote of the passage the Comment is about.");
        // The positions have to hold the quoted text.
        let elsewhere = add_comment(&core, &grace, from_editor(BASE64.encode(&start), "it thrice")).unwrap_err();
        assert_eq!(elsewhere.message(), "Select the passage again.");

        // A long selection is kept, with the start of its text.
        let long_page = page(&core, &grace, &area_of(&core, &grace, &page_id), "Long");
        let long = format!("Start{}", " and again".repeat(MAX_QUOTE_LENGTH / 10));
        written(&core, &grace, &long_page, &long);
        let (_, found) = crate::passage::find(&core.live().open(&long_page).unwrap().doc, &long);
        let (long_start, long_end) = found[0].anchor.encode();
        let selected = NewComment {
            page_id: long_page.clone(),
            text: "Long.".into(),
            quote: Some(long.clone()),
            anchor: Some(Anchor { start: BASE64.encode(&long_start), end: BASE64.encode(&long_end) }),
            ..NewComment::default()
        };
        let kept = add_comment(&core, &grace, selected).unwrap().output.passage.unwrap().quote;
        assert_eq!(kept.chars().count(), MAX_QUOTE_LENGTH);
        assert!(kept.starts_with("Start and again") && kept.ends_with('\u{2026}'));
        let with_section = NewComment { section: Some("Notes".into()), ..from_editor(BASE64.encode(&start), "it twice") };
        assert_eq!(add_comment(&core, &grace, with_section).unwrap_err().message(), "Give either the anchor of the passage or its Section, not both.");
        let occurrence_alone = NewComment { anchor: None, section_occurrence: Some(2), ..from_editor(BASE64.encode(&start), "Run") };
        assert_eq!(
            add_comment(&core, &grace, occurrence_alone).unwrap_err().message(),
            "Give the Section whose occurrence section_occurrence counts, or leave it out."
        );
    }

    #[test]
    fn a_passage_whose_paragraph_someone_splits_in_the_editor_stays_in_the_page_where_its_words_are() {
        use yrs::updates::decoder::Decode;
        use yrs::{GetString, ReadTxn, Text, Transact, XmlElementPrelim, XmlFragment, XmlOut, XmlTextPrelim};
        let Engineering { core, grace, page_id, .. } = engineering();
        written(&core, &grace, &page_id, "We deploy on Monday after the review.");
        on_passage(&core, &grace, &page_id, "Monday after the review", None).unwrap();

        // Someone presses Enter before "Monday": the editor moves the rest of
        // the paragraph into a new one, made of new text.
        let open = core.live().open(&page_id).unwrap();
        let editor = yrs::Doc::new();
        let state = open.doc.transact().encode_state_as_update_v1(&Default::default());
        editor.transact_mut().apply_update(yrs::Update::decode_v1(&state).unwrap()).unwrap();
        let fragment = editor.get_or_insert_xml_fragment("default");
        {
            let mut txn = editor.transact_mut();
            let Some(XmlOut::Element(paragraph)) = fragment.get(&txn, 0) else { panic!("no paragraph") };
            let Some(XmlOut::Text(text)) = paragraph.get(&txn, 0) else { panic!("no text") };
            let words = text.get_string(&txn);
            let at = words.find("Monday").unwrap() as u32;
            text.remove_range(&mut txn, at, words.len() as u32 - at);
            let moved = fragment.insert(&mut txn, 1, XmlElementPrelim::empty("paragraph"));
            moved.insert(&mut txn, 0, XmlTextPrelim::new("Monday after the review."));
        }
        let update = editor.transact().encode_state_as_update_v1(&open.doc.transact().state_vector());
        core.live().apply(&open, &update, &crate::live::Author::member(&id_of(&grace))).unwrap();

        let thread = listed(&core, &grace, &page_id, false).threads.remove(0);
        assert_eq!(thread.passage.as_ref().map(|passage| passage.in_page), Some(true));
        assert_eq!(passage_now(&core, &page_id, &thread).as_deref(), Some("Monday after the review"));
        // Listing only reads: the positions found again are kept once the
        // Page is saved, and then hold the text themselves.
        let stored = || -> Vec<u8> {
            core.db().query_row("SELECT passage_start FROM comment_threads", [], |row| row.get(0)).unwrap()
        };
        let lost = stored();
        assert_ne!(BASE64.encode(&lost), thread.passage.as_ref().unwrap().anchor.start);
        core.save_changed_pages().unwrap();
        assert_eq!(BASE64.encode(stored()), thread.passage.as_ref().unwrap().anchor.start);
        let again = listed(&core, &grace, &page_id, false).threads.remove(0);
        assert_eq!(again.passage.unwrap().anchor.start, thread.passage.unwrap().anchor.start);
    }

    #[test]
    fn a_quote_across_a_page_link_is_refused_saying_to_quote_around_it() {
        let Engineering { core, grace, area_id, page_id } = engineering();
        let setup = page(&core, &grace, &area_id, "Setup");
        written(&core, &grace, &page_id, &format!("Read [Setup](turtle:{setup}) first, then deploy."));
        let refused = on_passage(&core, &grace, &page_id, "Read Setup first", None).unwrap_err();
        assert_eq!(
            refused.message(),
            "The Page does not say \u{201c}Read Setup first\u{201d}. Quote the passage exactly as it reads, without Markdown formatting. A Mention, a Page link or a Status inside a passage is not part of its quote: quote the text before or after it."
        );
        let after = on_passage(&core, &grace, &page_id, "first, then deploy", None).unwrap();
        assert_eq!(passage_now(&core, &page_id, &after).as_deref(), Some("first, then deploy"));
    }
}
