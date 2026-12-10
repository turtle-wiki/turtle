//! Backup Targets: places outside Turtle where it writes the Export of every
//! Area but the Personal Areas by itself, once a day and when a Workspace
//! Admin asks. For now one Git repository, reached over HTTPS with an access
//! token (ADR-0021). A run replaces what the branch holds with one directory
//! per Area, commits only when something changed and pushes without force,
//! so the branch is either as it was or holds the whole new commit.

mod git;

use super::accounts::Nothing;
use super::{areas, export, Catalogue, Core, OpError, OpResult, Principal};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// How long after a run the next one is due by itself.
pub const RUN_EVERY: i64 = 24 * 60 * 60;

/// The branch a target writes to when none is given.
const DEFAULT_BRANCH: &str = "main";

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue
        .add(
            "list_backup_targets",
            "Lists the Backup Targets: where Turtle writes the Export of every Area but the Personal Areas by itself, once a day and when asked, with how the last run went. For now there is at most one, a Git repository. Its access token is never given back, only whether one is set. Only a Workspace Admin can list them.",
            list_backup_targets,
        )
        .changes = false;
    catalogue.add(
        "set_git_backup_target",
        "Makes a Git repository the Workspace's Backup Target, or changes the one there is. Turtle then writes the Export of every Area but the Personal Areas into the branch, as one directory per Area, once a day and on back_up_now, and replaces whatever else the branch holds, so give it a branch nothing else writes to. It reads as the Workspace Admin who sets the target, also Pages a Grant keeps from others, so the repository must be as private as the Workspace. Only a Workspace Admin can set it.",
        set_git_backup_target,
    );
    catalogue.add(
        "remove_backup_target",
        "Stops writing to a Backup Target and forgets it with its access token. What was written to it stays there. Only a Workspace Admin can remove it.",
        remove_backup_target,
    );
    catalogue.add(
        "back_up_now",
        "Writes the Export of every Area but the Personal Areas to a Backup Target now, and answers with the target once it is done, its last run telling how it went. Only one run happens at a time. Only a Workspace Admin can start it.",
        back_up_now,
    );
}

/// The Backup Targets there are.
#[derive(Debug, Serialize, JsonSchema)]
pub struct BackupTargets {
    pub targets: Vec<BackupTarget>,
    /// Whether an access token can be saved: whoever runs Turtle has set
    /// `TURTLE_SECRET_KEY`, which seals it (ADR-0021).
    pub can_keep_access_token: bool,
}

/// A place Turtle writes the Workspace's content to by itself.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupTarget {
    pub id: String,
    /// What kind of place it is: `git`, a Git repository, for now the only kind.
    pub kind: String,
    /// The repository's HTTPS address.
    pub address: String,
    /// The branch Turtle writes to.
    pub branch: String,
    /// Whether an access token is set; the token itself is never given back.
    pub has_access_token: bool,
    /// The name of the Workspace Admin who set it up, as whom a run reads.
    pub set_by: String,
    /// When it was last set up, in seconds since the Unix epoch.
    pub set_at: i64,
    /// How the last run went; none before the first.
    pub last_run: Option<BackupRun>,
    /// When the next run is due by itself, in seconds since the Unix epoch.
    pub next_run_at: i64,
}

/// How a run of a Backup Target went.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupRun {
    /// When it ran, in seconds since the Unix epoch.
    pub at: i64,
    pub outcome: BackupOutcome,
    /// The commit the branch held after it, for a run that worked.
    pub commit: Option<String>,
}

/// What a run came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BackupOutcome {
    /// It pushed a new commit.
    Pushed,
    /// Nothing had changed since the last commit, so it pushed none.
    Unchanged,
    /// The repository refused the access token, or wanted one.
    AccessRefused,
    /// There is no repository at the address, or the token may not see it.
    NotFound,
    /// The branch moved on while the run wrote to it; the next run starts from it as it is.
    BranchMoved,
    /// Turtle could not reach the repository's host.
    Unreachable,
    /// The program `git` is not installed where Turtle runs.
    NoGit,
    /// Whoever set the target up is no longer an active Workspace Admin;
    /// a Workspace Admin has to set it up again.
    SetByNoAdmin,
    /// The access token cannot be opened: `TURTLE_SECRET_KEY` is not set,
    /// or is not the key it was saved with. It has to be entered again.
    TokenUnreadable,
    /// Something else went wrong; Turtle's log says what.
    Failed,
}

impl BackupOutcome {
    fn stored(self) -> &'static str {
        match self {
            BackupOutcome::Pushed => "pushed",
            BackupOutcome::Unchanged => "unchanged",
            BackupOutcome::AccessRefused => "access_refused",
            BackupOutcome::NotFound => "not_found",
            BackupOutcome::BranchMoved => "branch_moved",
            BackupOutcome::Unreachable => "unreachable",
            BackupOutcome::NoGit => "no_git",
            BackupOutcome::SetByNoAdmin => "set_by_no_admin",
            BackupOutcome::TokenUnreadable => "token_unreadable",
            BackupOutcome::Failed => "failed",
        }
    }

    fn from_stored(stored: &str) -> BackupOutcome {
        [
            BackupOutcome::Pushed,
            BackupOutcome::Unchanged,
            BackupOutcome::AccessRefused,
            BackupOutcome::NotFound,
            BackupOutcome::BranchMoved,
            BackupOutcome::Unreachable,
            BackupOutcome::NoGit,
            BackupOutcome::SetByNoAdmin,
            BackupOutcome::TokenUnreadable,
        ]
        .into_iter()
        .find(|outcome| outcome.stored() == stored)
        .unwrap_or(BackupOutcome::Failed)
    }
}

impl From<git::Failure> for BackupOutcome {
    fn from(failure: git::Failure) -> BackupOutcome {
        match failure {
            git::Failure::NoGit => BackupOutcome::NoGit,
            git::Failure::AccessRefused => BackupOutcome::AccessRefused,
            git::Failure::NotFound => BackupOutcome::NotFound,
            git::Failure::BranchMoved => BackupOutcome::BranchMoved,
            git::Failure::Unreachable => BackupOutcome::Unreachable,
            git::Failure::Other => BackupOutcome::Failed,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GitBackupTarget {
    /// The repository's address, starting `https://`, such as
    /// `https://github.com/team/wiki-backup.git`. A user name the host wants
    /// with the token goes before the host, as in `https://oauth2@gitlab.com/…`.
    pub address: String,
    /// The branch to write to; `main` if absent.
    #[serde(default)]
    pub branch: Option<String>,
    /// An access token that may write to the repository, such as a GitHub
    /// fine-grained token or a GitLab project access token. If absent or empty, the
    /// one set before is kept while the address stays the same; a new
    /// address never gets the old token. Turtle keeps it sealed with
    /// `TURTLE_SECRET_KEY`, and refuses one while that is not set.
    #[serde(default)]
    pub access_token: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BackupTargetId {
    pub id: String,
}

fn require_workspace_admin(principal: &Principal) -> Result<(), OpError> {
    super::require_workspace_admin(principal, "Only a Workspace Admin can manage Backup Targets.")
}

pub fn list_backup_targets(core: &Core, principal: &Principal, _: Nothing) -> OpResult<BackupTargets> {
    require_workspace_admin(principal)?;
    Ok(BackupTargets { targets: all(&core.db())?, can_keep_access_token: core.secret_key.is_some() }.into())
}

pub fn set_git_backup_target(core: &Core, principal: &Principal, input: GitBackupTarget) -> OpResult<BackupTarget> {
    require_workspace_admin(principal)?;
    // A run reads as a person, so the Operator, who is none, sets no target.
    let set_by = areas::signed_in_member(principal, "Only a Workspace Admin can manage Backup Targets.")?;
    let address = valid_address(&input.address, core.local_repositories)?;
    let branch = valid_branch(input.branch.as_deref().unwrap_or(DEFAULT_BRANCH))?;
    let access_token = match input.access_token.as_deref().map(str::trim) {
        Some(token) if token.chars().any(char::is_whitespace) => {
            return Err(OpError::InvalidInput("Enter the access token as the host shows it, without spaces.".into()))
        }
        // An empty one, as a form sends for a field left empty, keeps the token set.
        Some("") | None => None,
        Some(_) if core.secret_key.is_none() => {
            return Err(OpError::InvalidInput(
                "Turtle can keep an access token only once whoever runs it sets TURTLE_SECRET_KEY. Ask them to set it.".into(),
            ))
        }
        Some(token) => Some(token.to_string()),
    };
    let db = core.db();
    let existing: Option<(String, String, String, String, String)> = db
        .query_row("SELECT id, address, branch, sealed_access_token, set_by FROM backup_targets", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
        })
        .optional()?;
    // Another repository, branch, token or reader starts afresh: the last
    // run, its commit and its failure were somewhere else, or are mended.
    let afresh = existing.as_ref().is_some_and(|(_, old_address, old_branch, _, old_set_by)| {
        *old_address != address || *old_branch != branch || access_token.is_some() || *old_set_by != set_by
    });
    let (id, kept) = match existing {
        // A new address never gets the old token.
        Some((id, old_address, _, old_sealed, _)) => (id, if old_address == address { old_sealed } else { String::new() }),
        None => (super::accounts::random_hex(16)?, String::new()),
    };
    let sealed = match (access_token, &core.secret_key) {
        (None, _) => kept,
        (Some(token), Some(key)) => key.seal(&token, &id)?,
        (Some(_), None) => unreachable!("a token without a key is refused above"),
    };
    db.execute(
        "INSERT INTO backup_targets (id, kind, address, branch, sealed_access_token, set_by, set_at) VALUES (?1, 'git', ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET address = ?2, branch = ?3, sealed_access_token = ?4, set_by = ?5, set_at = ?6",
        rusqlite::params![id, address, branch, sealed, set_by, core.now()],
    )?;
    if afresh {
        db.execute("UPDATE backup_targets SET last_run_at = NULL, last_outcome = NULL, last_commit = NULL WHERE id = ?1", [&id])?;
    }
    Ok(one(&db, &id)?.into())
}

pub fn remove_backup_target(core: &Core, principal: &Principal, input: BackupTargetId) -> OpResult<()> {
    require_workspace_admin(principal)?;
    let removed = core.db().execute("DELETE FROM backup_targets WHERE id = ?1", [&input.id])?;
    if removed == 0 {
        return Err(no_such_target());
    }
    Ok(().into())
}

pub fn back_up_now(core: &Core, principal: &Principal, input: BackupTargetId) -> OpResult<BackupTarget> {
    require_workspace_admin(principal)?;
    one(&core.db(), &input.id)?;
    let Some(_running) = start_running(core) else {
        return Err(OpError::Conflict("A Backup Target is being written to right now. Wait a moment and look again.".into()));
    };
    run(core, &input.id)?;
    Ok(one(&core.db(), &input.id)?.into())
}

/// Runs every Backup Target whose last run, or whose setting up, was
/// `RUN_EVERY` ago, unless one is running already. Called now and then
/// while Turtle runs.
pub fn run_due(core: &Core) -> Result<(), OpError> {
    let Some(_running) = start_running(core) else { return Ok(()) };
    let due: Vec<String> = {
        let db = core.db();
        let mut statement = db.prepare("SELECT id FROM backup_targets WHERE COALESCE(last_run_at, set_at) + ?1 <= ?2")?;
        let ids = statement.query_map([RUN_EVERY, core.now()], |row| row.get(0))?.collect::<Result<_, _>>()?;
        ids
    };
    for id in due {
        run(core, &id)?;
    }
    Ok(())
}

/// What Turtle tells its operator as it starts when a Backup Target keeps
/// an access token that nothing can open: `TURTLE_SECRET_KEY` is not set,
/// or is another key than the one the token was sealed with.
pub fn secret_key_notice(core: &Core) -> Result<Option<String>, OpError> {
    let sealed: Vec<(String, String)> = core
        .db()
        .prepare("SELECT id, sealed_access_token FROM backup_targets WHERE sealed_access_token != ''")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if sealed.is_empty() {
        return Ok(None);
    }
    Ok(match &core.secret_key {
        None => Some(
            "A Backup Target keeps an access token, and TURTLE_SECRET_KEY is not set, so Turtle cannot open it and backs up nothing there. Set TURTLE_SECRET_KEY to the key the token was saved with, or have a Workspace Admin enter the token again once it is set.".to_string(),
        ),
        Some(key) if sealed.iter().any(|(id, token)| key.open(token, id).is_none()) => Some(
            "A Backup Target's access token does not open with TURTLE_SECRET_KEY: it was saved with another key, so Turtle backs up nothing there. Set TURTLE_SECRET_KEY to the key the token was saved with, or have a Workspace Admin enter the token again.".to_string(),
        ),
        Some(_) => None,
    })
}

/// Holds `backup_running` unless a run holds it. A run that panicked leaves
/// it poisoned; it is taken all the same, as `write` starts afresh, so one
/// panic does not stop every later run.
fn start_running(core: &Core) -> Option<std::sync::MutexGuard<'_, ()>> {
    match core.backup_running.try_lock() {
        Ok(running) => Some(running),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// Removes what a run left behind when Turtle stopped during it.
pub fn remove_left_behind(directory: &Path) {
    if let Err(error) = std::fs::remove_dir_all(directory) {
        if error.kind() != std::io::ErrorKind::NotFound {
            eprintln!("Could not remove {}: {error}", directory.display());
        }
    }
}

/// Runs a target, which the caller holds `backup_running` for, and keeps
/// how it went.
fn run(core: &Core, id: &str) -> Result<(), OpError> {
    let (address, branch, sealed, set_by): (String, String, String, String) = core.db().query_row(
        "SELECT address, branch, sealed_access_token, set_by FROM backup_targets WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    // Bound first, so the database is not held while the run writes.
    let reading_as = reader(&core.db(), &set_by)?;
    let access_token = match (sealed.is_empty(), &core.secret_key) {
        (true, _) => Some(String::new()),
        (false, Some(key)) => key.open(&sealed, id),
        (false, None) => None,
    };
    let (outcome, commit) = match (reading_as, access_token) {
        (None, _) => (BackupOutcome::SetByNoAdmin, None),
        (_, None) => (BackupOutcome::TokenUnreadable, None),
        (Some(principal), Some(access_token)) => {
            let remote = git::Remote { address: &address, access_token: &access_token, local: core.local_repositories };
            let written = write(core, &principal, remote, &branch);
            remove_left_behind(&core.backup_work_dir);
            match written {
                Ok((outcome, commit)) => (outcome, Some(commit)),
                Err(Stopped::Git(failure)) => (failure.into(), None),
                Err(Stopped::Turtle(error)) => {
                    eprintln!("A Backup Target's run failed: {}", error.message());
                    (BackupOutcome::Failed, None)
                }
            }
        }
    };
    core.db().execute(
        "UPDATE backup_targets SET last_run_at = ?2, last_outcome = ?3, last_commit = ?4 WHERE id = ?1",
        rusqlite::params![id, core.now(), outcome.stored(), commit],
    )?;
    Ok(())
}

/// Whom a run reads as: the Workspace Admin who set the target up, while
/// they are one. Never a Personal Area of theirs (ADR-0008), which the
/// run leaves out itself.
fn reader(db: &Connection, set_by: &str) -> Result<Option<Principal>, OpError> {
    let still_admin: bool = db
        .query_row(
            "SELECT workspace_admin AND deactivated_at IS NULL AND NOT guest FROM members WHERE id = ?1",
            [set_by],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(false);
    Ok(still_admin.then(|| Principal::Member { id: set_by.to_string(), workspace_admin: true, session: None, token: None }))
}

enum Stopped {
    Git(git::Failure),
    Turtle(OpError),
}

impl From<git::Failure> for Stopped {
    fn from(failure: git::Failure) -> Stopped {
        Stopped::Git(failure)
    }
}

impl From<OpError> for Stopped {
    fn from(error: OpError) -> Stopped {
        Stopped::Turtle(error)
    }
}

impl From<std::io::Error> for Stopped {
    fn from(error: std::io::Error) -> Stopped {
        Stopped::Turtle(anyhow::Error::from(error).into())
    }
}

/// Writes the Export of every Area but the Personal Areas into the branch,
/// and gives what came of it with the commit the branch then holds.
fn write(core: &Core, principal: &Principal, remote: git::Remote, branch: &str) -> Result<(BackupOutcome, String), Stopped> {
    remove_left_behind(&core.backup_work_dir);
    let directory = core.backup_work_dir.join("repository");
    std::fs::create_dir_all(&directory)?;
    let work = git::Work::start(&directory, remote)?;
    let parent = work.fetch(branch)?;

    let listed = areas::list_areas(core, principal, Nothing {})?.output.areas;
    let mut names = export::Names::default();
    // Git's own directory is no Area's.
    names.claim(".git", &[""]);
    let mut count = 0;
    for area in listed.into_iter().filter(|area| !area.personal) {
        let name = names.claim(&export::file_name_of(&area.name), &[""]);
        let zip_path = core.backup_work_dir.join("area.zip");
        let file = std::fs::File::create(&zip_path)?;
        export::write_area(core, principal, &area.id, file)?;
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&zip_path)?).map_err(|error| OpError::from(anyhow::Error::from(error)))?;
        zip.extract(directory.join(&name)).map_err(|error| OpError::from(anyhow::Error::from(error)))?;
        std::fs::remove_file(&zip_path)?;
        count += 1;
    }

    let message = match count {
        1 => "Back up 1 Area from Turtle".to_string(),
        _ => format!("Back up {count} Areas from Turtle"),
    };
    match work.commit(parent.as_deref(), &message)? {
        None => Ok((BackupOutcome::Unchanged, parent.unwrap_or_default())),
        Some(commit) => {
            work.push(&commit, branch)?;
            Ok((BackupOutcome::Pushed, commit))
        }
    }
}

/// Every target there is.
fn all(db: &Connection) -> Result<Vec<BackupTarget>, OpError> {
    let mut statement = db.prepare(&format!("{SELECT} ORDER BY backup_targets.set_at, backup_targets.id"))?;
    let targets = statement.query_map([], target_of)?.collect::<Result<_, _>>()?;
    Ok(targets)
}

fn one(db: &Connection, id: &str) -> Result<BackupTarget, OpError> {
    db.query_row(&format!("{SELECT} WHERE backup_targets.id = ?1"), [id], target_of).optional()?.ok_or_else(no_such_target)
}

const SELECT: &str = "SELECT backup_targets.id, kind, address, branch, sealed_access_token != '', members.name, set_at,
                             last_run_at, last_outcome, last_commit
                      FROM backup_targets JOIN members ON members.id = backup_targets.set_by";

fn target_of(row: &rusqlite::Row) -> rusqlite::Result<BackupTarget> {
    let set_at: i64 = row.get(6)?;
    let last_run_at: Option<i64> = row.get(7)?;
    let last_outcome: Option<String> = row.get(8)?;
    let last_commit: Option<String> = row.get(9)?;
    Ok(BackupTarget {
        id: row.get(0)?,
        kind: row.get(1)?,
        address: row.get(2)?,
        branch: row.get(3)?,
        has_access_token: row.get(4)?,
        set_by: row.get(5)?,
        set_at,
        last_run: last_run_at.map(|at| BackupRun {
            at,
            outcome: BackupOutcome::from_stored(last_outcome.as_deref().unwrap_or_default()),
            commit: last_commit.filter(|commit| !commit.is_empty()),
        }),
        next_run_at: last_run_at.unwrap_or(set_at) + RUN_EVERY,
    })
}

fn no_such_target() -> OpError {
    OpError::NotFound("There is no such Backup Target.".into())
}

/// An address Git may write to: HTTPS, or with `local` a repository on
/// Turtle's own disk, given as an absolute path.
fn valid_address(address: &str, local: bool) -> Result<String, OpError> {
    let address = address.trim();
    if address.is_empty() {
        return Err(OpError::InvalidInput("Enter the address of the repository.".into()));
    }
    if address.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(OpError::InvalidInput("Enter the address of the repository without spaces.".into()));
    }
    if let Some(rest) = address.strip_prefix("https://") {
        let authority = rest.split('/').next().unwrap_or_default();
        let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
        if host.is_empty() || rest.len() <= authority.len() + 1 {
            return Err(OpError::InvalidInput("Enter the whole address of the repository, such as https://github.com/team/wiki-backup.git.".into()));
        }
        if authority.rsplit_once('@').is_some_and(|(user, _)| user.contains(':')) {
            return Err(OpError::InvalidInput("Leave the token out of the address, and enter it as the access token.".into()));
        }
        return Ok(address.to_string());
    }
    if local && Path::new(address).is_absolute() {
        return Ok(address.to_string());
    }
    Err(OpError::InvalidInput("Enter an address that starts with https://.".into()))
}

/// A branch name Git takes, kept to what needs no explaining.
fn valid_branch(branch: &str) -> Result<String, OpError> {
    let branch = branch.trim();
    let fine = !branch.is_empty()
        && branch.len() <= 200
        && branch.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
        && !branch.starts_with(['-', '.', '/'])
        && !branch.ends_with(['.', '/'])
        && !branch.ends_with(".lock")
        && !branch.contains("..")
        && !branch.contains("//")
        && !branch.contains("/.");
    if fine {
        Ok(branch.to_string())
    } else {
        Err(OpError::InvalidInput("Enter a branch name of letters, digits, hyphens, dots and slashes, such as main.".into()))
    }
}

#[cfg(test)]
mod tests;
