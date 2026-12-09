//! Files an operation makes for its caller to fetch afterwards, such as the
//! ZIP of an Export. Sent in base64 in the operation's answer, a file is
//! held in memory several times over (docs/memory.md); a download is
//! written to a file beside the database as it is made, and sent from there
//! by `GET /api/downloads/{id}`, a piece at a time. This mirrors how a ZIP
//! to import is uploaded ahead of the import (ADR-0014).
//!
//! A download belongs to whoever asked for it and is sent once. It is kept
//! for an hour at most, and each person has one at a time: a new one takes
//! the place of the last. What is known of them is held in memory, so none
//! outlasts Turtle stopping.

use super::{Core, OpError, Principal};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// How long a download nobody fetched is kept, in seconds.
const KEPT_FOR: i64 = 60 * 60;

/// The downloads waiting to be fetched.
#[derive(Default)]
pub struct Downloads {
    known: Mutex<HashMap<String, Known>>,
}

struct Known {
    /// Who asked for it, as `owner_of` names them: only they can fetch it.
    owner: String,
    path: PathBuf,
    file_name: String,
    content_type: &'static str,
    /// When it was made, in seconds since the Unix epoch.
    made_at: i64,
}

/// A download while it is written: removed again unless it is kept.
pub struct Making {
    id: String,
    owner: String,
    path: PathBuf,
    file: File,
    kept: bool,
}

/// Begins a download for someone signed in.
pub fn make(core: &Core, principal: &Principal) -> Result<Making, OpError> {
    let owner = super::import::owner_of(principal)?;
    forget_old(core);
    let directory = core.downloads_dir();
    std::fs::create_dir_all(directory).map_err(|error| OpError::Internal(error.into()))?;
    let id = super::import::new_id()?;
    let path = directory.join(&id);
    let file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| OpError::Internal(error.into()))?;
    Ok(Making { id, owner, path, file, kept: false })
}

impl Making {
    /// The file to write the download to.
    pub fn file(&mut self) -> &mut File {
        &mut self.file
    }

    /// Keeps the download, now that it is written, for its owner to fetch
    /// under `file_name`, and says where.
    pub fn keep(mut self, core: &Core, file_name: String, content_type: &'static str) -> Result<String, OpError> {
        self.file.sync_data().map_err(|error| OpError::Internal(error.into()))?;
        let mut known = core.downloads().known.lock().unwrap();
        // One download each: the last one gives way.
        known.retain(|_, download| {
            let earlier = download.owner == self.owner;
            if earlier {
                remove(&download.path);
            }
            !earlier
        });
        let made = Known { owner: self.owner.clone(), path: self.path.clone(), file_name, content_type, made_at: core.now() };
        known.insert(self.id.clone(), made);
        self.kept = true;
        Ok(format!("/api/downloads/{}", self.id))
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        if !self.kept {
            remove(&self.path);
        }
    }
}

/// A download taken to be sent: its file, opened, and what to send it as.
/// Nobody can take it again.
pub struct Taken {
    pub file: File,
    pub file_name: String,
    pub content_type: &'static str,
    /// How large it is, in bytes.
    pub bytes: u64,
}

/// Takes a download of the principal's to send it. Someone else's answers
/// as one that does not exist.
pub fn take(core: &Core, principal: &Principal, id: &str) -> Result<Taken, OpError> {
    let owner = super::import::owner_of(principal)?;
    forget_old(core);
    let mut known = core.downloads().known.lock().unwrap();
    if known.get(id).is_none_or(|download| download.owner != owner) {
        return Err(gone());
    }
    let download = known.remove(id).expect("it was just found");
    let opened = File::open(&download.path).and_then(|file| Ok((file.metadata()?.len(), file)));
    // Once it is open, the file is read through what was opened; a file
    // that cannot be opened is no use either.
    remove(&download.path);
    let (bytes, file) = opened.map_err(|error| {
        eprintln!("a download's file could not be opened: {error}");
        gone()
    })?;
    Ok(Taken { file, file_name: download.file_name, content_type: download.content_type, bytes })
}

fn gone() -> OpError {
    OpError::NotFound(
        "There is no such download. A download is sent once, gives way to a newer one of yours and is kept for an hour at most. Export again.".into(),
    )
}

/// Lets go of the downloads nobody fetched for an hour.
pub fn forget_old(core: &Core) {
    let now = core.now();
    core.downloads().known.lock().unwrap().retain(|_, download| {
        let kept = now - download.made_at < KEPT_FOR;
        if !kept {
            remove(&download.path);
        }
        kept
    });
}

/// Removes what an earlier run of Turtle left behind: no download outlasts
/// Turtle stopping, since what is known of them is not kept.
pub fn remove_left_behind(directory: &Path) {
    let _ = std::fs::remove_dir_all(directory);
}

fn remove(path: &Path) {
    // A file already gone is as wanted.
    let _ = std::fs::remove_file(path);
}
