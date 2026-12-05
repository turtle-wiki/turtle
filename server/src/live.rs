//! Pages that are open in memory while people edit them, and how they get
//! back into the database.

use crate::model::Block;
use crate::ops::Clock;
use anyhow::Context;
use rusqlite::{Connection, OptionalExtension};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::broadcast;
use yrs::updates::decoder::Decode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};

// The first byte of every editing frame says what the rest is.
/// A document update, in both directions.
pub const FRAME_UPDATE: u8 = 0;
/// Presence (who is here, where their cursor is). Relayed, never interpreted.
pub const FRAME_PRESENCE: u8 = 1;
/// Sent by the server when someone joins, asking the others to announce themselves.
pub const FRAME_PRESENCE_REQUEST: u8 = 2;
/// An Agent's change, sent by the server only: the length of the Agent as
/// presence shows it (JSON), that JSON, then the update. Editors mark exactly
/// this change with the Agent's name.
pub const FRAME_AGENT_UPDATE: u8 = 3;
/// The Page's Tags as they are now, as a JSON list, sent by the server
/// whenever they change. They are not part of the content.
pub const FRAME_TAGS: u8 = 4;
/// Sent by the server, empty, whenever a Comment on the Page is written,
/// deleted, or its Thread resolved or reopened, or the passage of a Thread
/// is found at new positions, so editors fetch the Comments again. They are
/// not part of the content.
pub const FRAME_COMMENTS: u8 = 5;
/// What the Page is a Template for, as JSON: "area", "workspace", or null for
/// a Page that is none. Sent by the server whenever it changes. It is not
/// part of the content.
pub const FRAME_TEMPLATE: u8 = 6;

/// The connection a frame came from when Turtle itself made the change.
pub const FROM_TURTLE: u64 = 0;

pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(payload.len() + 1);
    frame.push(kind);
    frame.extend_from_slice(payload);
    frame
}

/// How long changes may stay unrecorded while people keep editing: a Version
/// is recorded at the latest this many seconds after the first of them.
pub const VERSION_INTERVAL: i64 = 120;

/// A Page that is open in memory.
pub struct OpenPage {
    id: String,
    pub doc: Doc,
    /// Frames for everyone connected, tagged with the connection that sent them.
    pub frames: broadcast::Sender<(u64, Vec<u8>)>,
    /// Held while the content is changed or read for a Version, so that a
    /// change and its author are always recorded together.
    state: Mutex<PageState>,
    /// Held while a Version is recorded, so that recordings of the same Page
    /// never interleave: a restore and its Version stay one step.
    recording: Mutex<()>,
    /// The Agents that changed the Page, in the order they first did; each
    /// appears to the editors under a presence client of its own.
    agents: Mutex<Vec<Author>>,
    /// The passages of the Page's Threads, followed through every change.
    /// Taken after `state` and never while the database is held.
    passages: Mutex<Following>,
}

/// The passages of an open Page's Threads as they are followed.
#[derive(Default)]
struct Following {
    /// None until they are first asked for or the Page is first changed.
    followed: Option<crate::passage::Followed>,
    /// A Thread was started or deleted since they were read from the database.
    stale: bool,
}

/// A Thread's passage in an open Page as it is now: the Thread, whether any
/// of the passage's text is in the Page, and its two positions.
pub type PassageNow = (String, bool, Vec<u8>, Vec<u8>);

/// Presence clients of Agents are numbered from here. Editors pick 32-bit
/// client ids, so these never collide with one.
const FIRST_AGENT_CLIENT: u64 = 1 << 32;

/// Who made a change. Only who they are: names are looked up when shown, so
/// a renamed Agent stays one author.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Author {
    /// A Member, by ID.
    Member(String),
    /// An Agent acting for a person, a Member or Guest, through one of their
    /// Tokens. It has no identity of its own, so it is known by the Token's
    /// name as it was.
    AgentForMember { member_id: String, agent: String },
    /// A standalone Agent, by ID.
    Agent(String),
}

impl Author {
    /// How an author is stored beside what they did, for Versions and the
    /// Trash alike: a Member's ID, a standalone Agent's ID, and the name of
    /// the Token an Agent acted through for the Member, '' for none.
    pub fn stored(&self) -> (Option<&str>, Option<&str>, &str) {
        match self {
            Author::Member(id) => (Some(id), None, ""),
            Author::AgentForMember { member_id, agent } => (Some(member_id), None, agent),
            Author::Agent(id) => (None, Some(id), ""),
        }
    }

    #[cfg(test)]
    pub fn member(member_id: &str) -> Author {
        Author::Member(member_id.to_string())
    }
}


#[derive(Default)]
struct PageState {
    /// Changed since it was last written to the database.
    unsaved: bool,
    /// Editing connections open on the Page.
    connections: usize,
    /// Changes no Version holds yet.
    unrecorded: Option<Unrecorded>,
}

struct Unrecorded {
    /// When the first of them arrived.
    since: i64,
    /// Who made them.
    authors: BTreeSet<Author>,
}

/// Every open Page, with its own database connection so live editing does
/// not wait behind operations.
pub struct Pages {
    db: Mutex<Connection>,
    open: Mutex<HashMap<String, Arc<OpenPage>>>,
    clock: Clock,
    /// The clock of the latest presence sent for an Agent, on any Page. An
    /// editor remembers the clock of every presence it saw, across
    /// reconnecting, and ignores one that is not newer; kept with each Page
    /// it would start anew whenever a Page is let go of and opened again.
    agent_clock: Mutex<u64>,
}

impl Pages {
    pub fn new(db: Connection, clock: Clock) -> Pages {
        Pages { db: Mutex::new(db), open: Mutex::new(HashMap::new()), clock, agent_clock: Mutex::new(0) }
    }

    /// The Page, loaded from the database the first time it is asked for.
    /// Does not check that it exists or who may see it.
    pub fn open(&self, id: &str) -> anyhow::Result<Arc<OpenPage>> {
        let mut open = self.open.lock().unwrap();
        if let Some(page) = open.get(id) {
            return Ok(page.clone());
        }
        let doc = Doc::new();
        let stored: Option<Vec<u8>> = {
            let db = self.db.lock().unwrap();
            let mut statement = db.prepare("SELECT state FROM pages WHERE id = ?1")?;
            let mut rows = statement.query([id])?;
            match rows.next()? {
                Some(row) => Some(row.get(0)?),
                None => None,
            }
        };
        if let Some(state) = stored {
            let update = Update::decode_v1(&state).context("stored page is unreadable")?;
            doc.transact_mut().apply_update(update)?;
        }
        let (frames, _) = broadcast::channel(1024);
        let page = Arc::new(OpenPage {
            id: id.to_string(),
            doc,
            frames,
            state: Mutex::new(PageState::default()),
            recording: Mutex::new(()),
            agents: Mutex::new(Vec::new()),
            passages: Mutex::new(Following::default()),
        });
        open.insert(id.to_string(), page.clone());
        Ok(page)
    }

    /// A Page's content as it is now: from memory when it is open, and as
    /// stored otherwise, without opening it, so reading many Pages leaves
    /// none of them in memory. Does not check who may see it.
    pub fn content(&self, id: &str) -> anyhow::Result<Vec<Block>> {
        // Held while reading the database, as `open` does, so the Page
        // cannot be opened and changed in between.
        let open = self.open.lock().unwrap();
        if let Some(page) = open.get(id) {
            return Ok(crate::ydoc::read(&page.doc));
        }
        let db = self.db.lock().unwrap();
        let stored: Option<Vec<u8>> =
            db.query_row("SELECT state FROM pages WHERE id = ?1", [id], |row| row.get(0)).optional()?;
        match stored {
            Some(state) => crate::ydoc::read_state(&state),
            None => Ok(Vec::new()),
        }
    }

    /// Saves an open Page and lets go of it, unless someone has it open or
    /// changes to it wait to be recorded: so writing many Pages, as an import
    /// does, leaves none of them in memory. Says whether it was saved, for
    /// the caller to pass on as `save_changed` does.
    pub fn let_go(&self, id: &str) -> anyhow::Result<bool> {
        // Held throughout, so the Page cannot be opened in between: whoever
        // opens it next reads what is saved here.
        let mut open = self.open.lock().unwrap();
        let Some(page) = open.get(id) else { return Ok(false) };
        let saved = {
            let Some(mut state) = unused(page) else { return Ok(false) };
            if state.unsaved {
                self.store(page)?;
            }
            std::mem::take(&mut state.unsaved)
        };
        open.remove(id);
        Ok(saved)
    }

    /// Lets go of every open Page that nobody uses and that has nothing left
    /// to save, so memory does not grow with every Page ever opened. Meant
    /// for after a round of saving and recording: a Page changed since waits
    /// for the next round.
    pub fn let_go_of_unused(&self) {
        // Held throughout, as in `let_go`. Nothing is written here, so opening
        // a Page never waits on the database for this.
        self.open.lock().unwrap().retain(|_, page| unused(page).is_none_or(|state| state.unsaved));
    }

    /// How many Pages are open in memory.
    #[cfg(test)]
    pub fn open_count(&self) -> usize {
        self.open.lock().unwrap().len()
    }

    /// Whether the Page is open in memory.
    #[cfg(test)]
    pub fn is_open(&self, id: &str) -> bool {
        self.open.lock().unwrap().contains_key(id)
    }

    /// Drops a Page removed for good from memory with any changes not yet
    /// saved or recorded, so it is never written back.
    pub fn forget(&self, id: &str) {
        let Some(page) = self.open.lock().unwrap().remove(id) else { return };
        let mut state = page.state.lock().unwrap();
        state.unsaved = false;
        state.unrecorded = None;
    }

    /// Tells everyone who has the Page open its Tags as they are now. A Page
    /// nobody has open is left closed: it is read with its Tags when opened.
    pub fn tags_changed(&self, page_id: &str, tags: &[String]) {
        let Some(page) = self.open.lock().unwrap().get(page_id).cloned() else { return };
        let Ok(tags) = serde_json::to_vec(tags) else { return };
        let _ = page.frames.send((FROM_TURTLE, frame(FRAME_TAGS, &tags)));
    }

    /// Tells everyone who has the Page open what it is a Template for now,
    /// `template` being that as the frame says it. A Page nobody has open is
    /// left closed: it is read with its mark when opened.
    pub fn template_changed(&self, page_id: &str, template: &impl serde::Serialize) {
        let Some(page) = self.open.lock().unwrap().get(page_id).cloned() else { return };
        let Ok(template) = serde_json::to_vec(template) else { return };
        let _ = page.frames.send((FROM_TURTLE, frame(FRAME_TEMPLATE, &template)));
    }

    /// Tells everyone who has the Page open that its Comments changed. Only
    /// that: each fetches them as they may see them.
    pub fn comments_changed(&self, page_id: &str) {
        let Some(page) = self.open.lock().unwrap().get(page_id).cloned() else { return };
        page.passages.lock().unwrap().stale = true;
        let _ = page.frames.send((FROM_TURTLE, vec![FRAME_COMMENTS]));
    }

    /// Applies a Member's update from an editor to an open Page. Passing it
    /// on to the other editors is the caller's. Says whether the passage of
    /// a Thread was found at new positions: then the caller, once it passed
    /// the update on, tells the editors with `passages_moved`, so none
    /// fetches positions in a change it does not have yet.
    pub fn apply(&self, page: &OpenPage, update: &[u8], author: &Author) -> anyhow::Result<bool> {
        let update = Update::decode_v1(update).context("unreadable update")?;
        let mut state = page.state.lock().unwrap();
        let mut following = self.following(page, &mut state, false);
        page.doc.transact_mut().apply_update(update)?;
        self.changed(&mut state, author);
        Ok(look_for_passages(page, &mut following))
    }

    /// Tells the editors of an open Page to fetch the Comments, and with
    /// them the new positions of passages, again.
    pub fn passages_moved(&self, page: &OpenPage) {
        let _ = page.frames.send((FROM_TURTLE, vec![FRAME_COMMENTS]));
    }

    /// The passages of an open Page's Threads as they are now. Reads the
    /// Threads from the database, so one started a moment ago is among them.
    pub fn passages(&self, page: &OpenPage) -> Vec<PassageNow> {
        let mut state = page.state.lock().unwrap();
        let following = self.following(page, &mut state, true);
        let Some(followed) = &following.followed else { return Vec::new() };
        let now = |passage: &crate::passage::FollowedPassage| {
            let (start, end) = passage.anchor.encode();
            (passage.thread_id.clone(), passage.in_page, start, end)
        };
        followed.passages().iter().map(now).collect()
    }

    /// The Page's passages, followed from now on if they were not yet: to be
    /// taken before the Page is changed, by a caller holding `page.state`,
    /// so that what stands around each passage is seen before the change
    /// that may lose its positions. `fresh` reads the Threads again even
    /// when none is known to have been started or deleted. A passage found
    /// at new positions as it is taken in is saved with the Page, and the
    /// editors are told: they have the content those positions are in.
    fn following<'p>(&self, page: &'p OpenPage, state: &mut PageState, fresh: bool) -> MutexGuard<'p, Following> {
        let mut following = page.passages.lock().unwrap();
        if fresh || following.stale || following.followed.is_none() {
            let stored = self.stored_passages(&page.id);
            // Also after a failure: not read again with every change, but
            // when a Thread is next started or deleted or the Comments listed.
            following.stale = false;
            let followed = following.followed.get_or_insert_with(Default::default);
            match stored {
                Ok(stored) => {
                    if followed.take_in(stored, &page.doc) {
                        state.unsaved = true;
                        self.passages_moved(page);
                    }
                }
                Err(error) => eprintln!("reading the passages of Page {} failed: {error:#}", page.id),
            }
        }
        following
    }

    /// The passages of a Page's Threads as stored.
    fn stored_passages(&self, page_id: &str) -> rusqlite::Result<Vec<crate::passage::Stored>> {
        let db = self.db.lock().unwrap();
        let mut statement = db.prepare(
            "SELECT id, quote, passage_start, passage_end FROM comment_threads
             WHERE page_id = ?1 AND quote IS NOT NULL AND passage_start IS NOT NULL AND passage_end IS NOT NULL",
        )?;
        let rows = statement.query_map([page_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
        rows.collect()
    }

    /// Makes the content of an open Page equal to the given blocks, changing
    /// only what differs so that people editing at the same moment keep
    /// their work and their cursor. Connected editors receive the change.
    /// Says whether anything changed. Tests change Pages this way, as an
    /// editor would; operations change them through `change_as_version`.
    #[cfg(test)]
    pub fn write(&self, page: &OpenPage, blocks: &[Block], author: &Author) -> bool {
        let (update, moved) = {
            let mut state = page.state.lock().unwrap();
            let mut following = self.following(page, &mut state, false);
            let Some(update) = crate::ydoc::write(&page.doc, blocks) else { return false };
            self.changed(&mut state, author);
            (update, look_for_passages(page, &mut following))
        };
        let _ = page.frames.send((FROM_TURTLE, frame(FRAME_UPDATE, &update)));
        if moved {
            self.passages_moved(page);
        }
        true
    }

    /// Notes a change, to be saved and recorded.
    fn changed(&self, state: &mut PageState, author: &Author) {
        let now = (self.clock)();
        state.unsaved = true;
        state
            .unrecorded
            .get_or_insert_with(|| Unrecorded { since: now, authors: BTreeSet::new() })
            .authors
            .insert(author.clone());
    }

    /// Says that an editing connection opened on the Page.
    pub fn connected(&self, page: &OpenPage) {
        page.state.lock().unwrap().connections += 1;
    }

    /// Says that an editing connection closed. When it was the last one, the
    /// changes since the previous Version are recorded.
    pub fn disconnected(&self, page: &OpenPage) -> anyhow::Result<()> {
        let last = {
            let mut state = page.state.lock().unwrap();
            state.connections = state.connections.saturating_sub(1);
            state.connections == 0
        };
        if last {
            self.record(page)?;
        }
        Ok(())
    }

    /// Records the unrecorded changes of every Page whose first unrecorded
    /// change is `VERSION_INTERVAL` old.
    pub fn record_due(&self) -> anyhow::Result<()> {
        let now = (self.clock)();
        each_open(self.all_open(), |_, page| {
            let due = page
                .state
                .lock()
                .unwrap()
                .unrecorded
                .as_ref()
                .is_some_and(|unrecorded| now - unrecorded.since >= VERSION_INTERVAL);
            if due {
                self.record(page)?;
            }
            Ok(())
        })
    }

    /// Records the unrecorded changes of every Page, as Turtle stops.
    pub fn record_all(&self) -> anyhow::Result<()> {
        each_open(self.all_open(), |_, page| self.record(page).map(|_| ()))
    }

    /// Changes an open Page as `change` makes of its content, changing only
    /// what differs, as a Version of its own. The changes made before are
    /// recorded first, so the history keeps them apart. Connected editors
    /// receive the change, and are told which Agent made it. Returns the
    /// number of the new Version, or nothing when the Page already said
    /// that; or why `change` refused, in which case nothing happens.
    pub fn change_as_version<E>(
        &self,
        page: &OpenPage,
        by: &Author,
        restored_from: Option<u32>,
        change: impl FnOnce(Vec<Block>) -> Result<Vec<Block>, E>,
    ) -> anyhow::Result<Result<Option<u32>, E>> {
        let _recording = page.recording.lock().unwrap();
        // Read, changed and read again in one step: an edit arriving meanwhile
        // is neither undone nor counted as this change.
        let (before, taken, after, update, moved) = {
            let mut state = page.state.lock().unwrap();
            let blocks = crate::ydoc::read(&page.doc);
            let before = crate::markdown::to_markdown(&blocks);
            let target = match change(blocks) {
                Ok(target) => target,
                Err(refused) => return Ok(Err(refused)),
            };
            let mut following = self.following(page, &mut state, false);
            let update = crate::ydoc::write(&page.doc, &target);
            state.unsaved |= update.is_some();
            let moved = look_for_passages(page, &mut following);
            let after = crate::markdown::to_markdown(&crate::ydoc::read(&page.doc));
            (before, state.unrecorded.take(), after, update, moved)
        };
        // A Member's change is an ordinary update. An Agent's names the Agent;
        // the change stands even when the Agent cannot be named.
        let agent = self.agent_shown(by).unwrap_or_else(|error| {
            eprintln!("naming an Agent on Page {} failed: {error:#}", page.id);
            None
        });
        let changed = update.is_some();
        if let Some(update) = update {
            let sent = match &agent {
                Some(user) => agent_update_frame(user, &update),
                None => frame(FRAME_UPDATE, &update),
            };
            let _ = page.frames.send((FROM_TURTLE, sent));
        }
        if moved {
            self.passages_moved(page);
        }
        // Editors take the announcement as their cue to show the Agent among
        // those present and in the Page's last edit, so it comes once the
        // Version is there.
        let announce = || {
            if let (true, Some(user)) = (changed, &agent) {
                announce_presence(page, &self.agent_clock, by, user.clone());
            }
        };
        let now = (self.clock)();
        if let Some(taken) = taken {
            if let Err(error) = self.insert_version(&page.id, &before, now, None, &taken.authors) {
                announce();
                // Both wait for the next round, together.
                let mut authors = taken.authors;
                authors.insert(by.clone());
                self.put_back(page, Unrecorded { since: taken.since, authors });
                return Err(error);
            }
        }
        let recorded = self.insert_version(&page.id, &after, now, restored_from, &BTreeSet::from([by.clone()]));
        if recorded.is_err() {
            self.put_back(page, Unrecorded { since: now, authors: BTreeSet::from([by.clone()]) });
        }
        announce();
        recorded.map(Ok)
    }

    /// Records the Page as it is now as a new Version holding the changes no
    /// Version holds yet, unless its content is that of the previous Version.
    fn record(&self, page: &OpenPage) -> anyhow::Result<Option<u32>> {
        let _recording = page.recording.lock().unwrap();
        self.record_holding(page)
    }

    /// `record` for a caller that holds `page.recording`.
    fn record_holding(&self, page: &OpenPage) -> anyhow::Result<Option<u32>> {
        // The changes and the content are taken together, so a change that
        // arrives meanwhile goes wholly into the next Version.
        let (taken, markdown) = {
            let mut state = page.state.lock().unwrap();
            let Some(taken) = state.unrecorded.take() else { return Ok(None) };
            (taken, crate::markdown::to_markdown(&crate::ydoc::read(&page.doc)))
        };
        let recorded = self.insert_version(&page.id, &markdown, (self.clock)(), None, &taken.authors);
        if recorded.is_err() {
            self.put_back(page, taken);
        }
        recorded
    }

    /// Puts changes that could not be recorded back, so the next round
    /// records them with whatever arrived meanwhile.
    fn put_back(&self, page: &OpenPage, taken: Unrecorded) {
        let mut state = page.state.lock().unwrap();
        match &mut state.unrecorded {
            Some(newer) => {
                newer.since = taken.since;
                newer.authors.extend(taken.authors);
            }
            None => state.unrecorded = Some(taken),
        }
    }

    fn insert_version(
        &self,
        page_id: &str,
        markdown: &str,
        now: i64,
        restored_from: Option<u32>,
        authors: &BTreeSet<Author>,
    ) -> anyhow::Result<Option<u32>> {
        let mut db = self.db.lock().unwrap();
        let transaction = db.transaction()?;
        let number = insert_version(&transaction, page_id, markdown, now, restored_from, authors)?;
        transaction.commit()?;
        Ok(number)
    }

    /// Stores a Page that is being created with its content, as its first
    /// Version by `by`, through the caller's connection: inside the
    /// transaction that creates the Page, so the Page is never there without
    /// its content. Only for a Page nobody can have open yet.
    pub fn store_new(db: &Connection, page_id: &str, blocks: &[Block], by: &Author, now: i64) -> anyhow::Result<()> {
        let doc = Doc::new();
        crate::ydoc::write(&doc, blocks);
        let state = doc.transact().encode_state_as_update_v1(&StateVector::default());
        db.execute("INSERT INTO pages (id, state) VALUES (?1, ?2)", rusqlite::params![page_id, state])?;
        let markdown = crate::markdown::to_markdown(&crate::ydoc::read(&doc));
        insert_version(db, page_id, &markdown, now, None, &BTreeSet::from([by.clone()]))?;
        Ok(())
    }

    /// Writes every changed Page to the database, calls `saved` with the ID
    /// of each, and returns how many there were.
    pub fn save_changed(&self, saved: impl Fn(&str)) -> anyhow::Result<usize> {
        let mut count = 0;
        each_open(self.all_open(), |id, page| {
            if !std::mem::take(&mut page.state.lock().unwrap().unsaved) {
                return Ok(());
            }
            if let Err(error) = self.store(page) {
                // Keep the page marked so the next round tries again.
                page.state.lock().unwrap().unsaved = true;
                return Err(error);
            }
            saved(id);
            count += 1;
            Ok(())
        })?;
        Ok(count)
    }

    /// Writes an open Page's content, as it is now, to the database, and
    /// with it the positions of the passages that were found again since:
    /// they are positions in this content.
    fn store(&self, page: &OpenPage) -> anyhow::Result<()> {
        // Read in one step: every change to the content is made while its
        // passages are held, so these positions are in this content.
        let (content, found_again) = {
            let following = page.passages.lock().unwrap();
            let content = page.doc.transact().encode_state_as_update_v1(&StateVector::default());
            (content, following.followed.as_ref().map(|followed| followed.unsaved()).unwrap_or_default())
        };
        {
            let mut db = self.db.lock().unwrap();
            let transaction = db.transaction()?;
            transaction.execute(
                "INSERT INTO pages (id, state) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET state = excluded.state",
                rusqlite::params![page.id, content],
            )?;
            for (thread_id, start, end) in &found_again {
                transaction.execute(
                    "UPDATE comment_threads SET passage_start = ?1, passage_end = ?2 WHERE id = ?3",
                    rusqlite::params![start, end, thread_id],
                )?;
            }
            transaction.commit()?;
        }
        if let Some(followed) = &mut page.passages.lock().unwrap().followed {
            for (thread_id, start, end) in &found_again {
                followed.saved(thread_id, start, end);
            }
        }
        Ok(())
    }

    fn all_open(&self) -> Vec<(String, Arc<OpenPage>)> {
        self.open
            .lock()
            .unwrap()
            .iter()
            .map(|(id, page)| (id.clone(), page.clone()))
            .collect()
    }
}

impl Pages {
    /// An Agent as editors show it, the same in its changes and its
    /// presence; none for a Member, whose changes carry no name.
    fn agent_shown(&self, author: &Author) -> anyhow::Result<Option<serde_json::Value>> {
        let db = self.db.lock().unwrap();
        Ok(match author {
            Author::Member(_) => None,
            Author::AgentForMember { member_id, agent } => {
                let member: String =
                    db.query_row("SELECT name FROM members WHERE id = ?1", [member_id], |row| row.get(0))?;
                Some(serde_json::json!({ "name": agent, "agent": true, "member": member }))
            }
            Author::Agent(id) => {
                let name: String = db.query_row("SELECT name FROM agents WHERE id = ?1", [id], |row| row.get(0))?;
                Some(serde_json::json!({ "name": name, "agent": true }))
            }
        })
    }
}

/// Looks for a Page's passages after a change to it, by a caller holding
/// `page.state`. Says whether one was found at new positions, so that the
/// editors are told once they were sent the change.
fn look_for_passages(page: &OpenPage, following: &mut Following) -> bool {
    following.followed.as_mut().is_some_and(|followed| followed.look(&page.doc))
}

/// Records the content as the Page's next Version, unless it is that of the
/// previous one, and returns its number. The caller's transaction makes the
/// Version and its authors one step.
fn insert_version(
    db: &Connection,
    page_id: &str,
    markdown: &str,
    now: i64,
    restored_from: Option<u32>,
    authors: &BTreeSet<Author>,
) -> anyhow::Result<Option<u32>> {
    let previous: Option<(u32, String)> = db
        .query_row(
            "SELECT number, markdown FROM versions WHERE page_id = ?1 ORDER BY number DESC LIMIT 1",
            [page_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    // A Page that has never been recorded starts out empty.
    let (last_number, last_markdown) = previous.unwrap_or((0, String::new()));
    if last_markdown == markdown {
        return Ok(None);
    }
    let number = last_number + 1;
    db.execute(
        "INSERT INTO versions (page_id, number, markdown, recorded_at, restored_from)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![page_id, number, markdown, now, restored_from],
    )?;
    for author in authors {
        let (member_id, agent_id, agent) = author.stored();
        db.execute(
            "INSERT INTO version_authors (page_id, number, member_id, agent_id, agent) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![page_id, number, member_id, agent_id, agent],
        )?;
    }
    Ok(Some(number))
}

/// The state of an open Page nobody uses, locked: nobody else holds it, no
/// editing connection is open on it and no changes to it wait to be
/// recorded. Its caller holds the open Pages, so nobody can take it up
/// meanwhile, and decides about changes that wait to be saved.
fn unused(page: &Arc<OpenPage>) -> Option<MutexGuard<'_, PageState>> {
    // Whoever else holds it, an editing connection or an operation changing
    // it, got it from the open Pages, so nobody new can now. Asked first: the
    // state of a Page nobody else holds is never locked by anyone else.
    if Arc::strong_count(page) > 1 {
        return None;
    }
    let state = page.state.lock().unwrap();
    (state.connections == 0 && state.unrecorded.is_none()).then_some(state)
}

/// What of a frame for the editors reaches someone not signed in, reading a
/// Public Turtle or through a Share Link: the content, the Tags and whether
/// the Page is a Template, as reading the Page tells them, but
/// nobody's presence, no Agent's name and no sign of Comments, which carry
/// names. Who is editing or wrote a change is not theirs to know, as
/// they are not told a Page's authors (ADR-0015); a Mention in the content
/// still shows its name. An Agent's change arrives as a plain update.
pub fn for_public_reader(frame_data: &[u8]) -> Option<Vec<u8>> {
    match frame_data.split_first() {
        Some((&FRAME_PRESENCE | &FRAME_PRESENCE_REQUEST | &FRAME_COMMENTS, _)) => None,
        Some((&FRAME_AGENT_UPDATE, mut payload)) => {
            let length = read_varuint(&mut payload)?;
            let update = payload.get(usize::try_from(length).ok()?..)?;
            Some(frame(FRAME_UPDATE, update))
        }
        _ => Some(frame_data.to_vec()),
    }
}

/// A `FRAME_AGENT_UPDATE` frame: the Agent, then its update.
fn agent_update_frame(agent: &serde_json::Value, update: &[u8]) -> Vec<u8> {
    let agent = agent.to_string();
    let mut payload = Vec::with_capacity(agent.len() + update.len() + 4);
    write_varuint(&mut payload, agent.len() as u64);
    payload.extend_from_slice(agent.as_bytes());
    payload.extend_from_slice(update);
    frame(FRAME_AGENT_UPDATE, &payload)
}

/// Tells the editors which Agent just changed the Page, as presence without
/// a cursor: Agents have none. An Agent acting for a person is named with
/// them. Editors forget it after a while unless the Agent writes again,
/// which is what an Agent being there means.
fn announce_presence(page: &OpenPage, agent_clock: &Mutex<u64>, author: &Author, user: serde_json::Value) {
    let client = {
        let mut agents = page.agents.lock().unwrap();
        let index = match agents.iter().position(|known| known == author) {
            Some(index) => index,
            None => {
                agents.push(author.clone());
                agents.len() - 1
            }
        };
        FIRST_AGENT_CLIENT + index as u64
    };
    let clock = {
        let mut clock = agent_clock.lock().unwrap();
        *clock += 1;
        *clock
    };
    let state = serde_json::json!({ "user": user }).to_string();
    let mut payload = Vec::new();
    write_varuint(&mut payload, 1);
    write_varuint(&mut payload, client);
    write_varuint(&mut payload, clock);
    write_varuint(&mut payload, state.len() as u64);
    payload.extend_from_slice(state.as_bytes());
    let _ = page.frames.send((FROM_TURTLE, frame(FRAME_PRESENCE, &payload)));
}

pub fn read_varuint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

pub fn write_varuint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Does something for each open Page. One that fails does not keep the
/// others from their turn; the first failure is returned once all had it.
fn each_open(
    pages: Vec<(String, Arc<OpenPage>)>,
    mut each: impl FnMut(&str, &OpenPage) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let mut first_failure = None;
    for (id, page) in pages {
        if let Err(error) = each(&id, &page) {
            first_failure.get_or_insert(error.context(format!("Page {id}")));
        }
    }
    first_failure.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_without_an_account_gets_content_and_tags_but_no_presence_agent_name_or_comments() {
        let update = [7u8, 8, 9];
        let agent = serde_json::json!({"agent": "Reviewer", "for": "Grace Hopper"});
        assert_eq!(for_public_reader(&agent_update_frame(&agent, &update)), Some(frame(FRAME_UPDATE, &update)));
        assert_eq!(for_public_reader(&frame(FRAME_UPDATE, &update)), Some(frame(FRAME_UPDATE, &update)));
        assert_eq!(for_public_reader(&frame(FRAME_TAGS, b"[\"Runbook\"]")), Some(frame(FRAME_TAGS, b"[\"Runbook\"]")));
        assert_eq!(for_public_reader(&frame(FRAME_TEMPLATE, b"\"area\"")), Some(frame(FRAME_TEMPLATE, b"\"area\"")));
        assert_eq!(for_public_reader(&frame(FRAME_PRESENCE, b"\x01\x05\x01\x04null")), None);
        assert_eq!(for_public_reader(&[FRAME_PRESENCE_REQUEST]), None);
        assert_eq!(for_public_reader(&[FRAME_COMMENTS]), None);
    }
}
