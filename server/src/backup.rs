//! `turtle backup <directory>`: writes a backup of the Turtle the
//! environment's settings name, while Turtle runs on its data directory or
//! while it is stopped, and changes nothing in it.
//!
//! A backup is a data directory: the database as of one moment, every file
//! that database names (ADR-0009) and the operator's log. Starting Turtle on
//! a copy of it is the restore. The search index is not in it, since Turtle
//! builds it from the database.

use crate::settings::Settings;
use crate::store;
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const COMMAND: &str = "backup";

/// The directories beside the database whose files it names by the hash of
/// their content (ADR-0009), each with what lists the names it holds.
const STORED_FILES: [(&str, &str); 4] = [
    ("attachments", "SELECT DISTINCT content_hash FROM attachments"),
    ("fonts", "SELECT DISTINCT content_hash FROM fonts"),
    ("pdf-logos", "SELECT DISTINCT logo_hash FROM pdf_styles WHERE logo_hash IS NOT NULL"),
    ("profile-pictures", "SELECT DISTINCT picture_hash FROM members WHERE picture_hash IS NOT NULL"),
];

/// What else Turtle keeps beside the database and no backup holds: the
/// search index, which Turtle builds from the database, and files that do
/// not outlast Turtle stopping, such as what a Backup Target's run sends.
#[cfg(test)]
const LEFT_OUT: [&str; 4] = ["search", "uploads", "downloads", "backup-work"];

/// How often a backup starts over when a file its database names was
/// removed while it was written, before it gives up.
const TRIES: usize = 5;

/// A file the database names: its directory and the hash it is stored under.
type StoredFile = (&'static str, String);

/// What a backup holds besides the database.
#[derive(Debug, PartialEq, Eq)]
struct Written {
    /// How many files it holds that the database names.
    files: usize,
    /// The files the database names that the data directory itself has
    /// lost, each as its path in the data directory.
    lost: Vec<String>,
}

/// Runs the command the arguments after the program's name give, on the
/// Turtle the environment's settings name. Says why when it writes nothing.
pub fn run(args: &[String]) -> Result<(), String> {
    let [_, target] = args else {
        return Err(format!("Use: turtle {COMMAND} <directory>, with a directory that does not exist yet or is empty."));
    };
    let settings = Settings::from_environment().map_err(|error| format!("{error:#}"))?;
    let target = Path::new(target);
    let written = write(&settings.data_dir, target, &mut || {})?;
    let files = match written.files {
        1 => "1 file".to_string(),
        files => format!("{files} files"),
    };
    println!("Wrote a backup of the Turtle in {} to {}: the database and {files}.", settings.data_dir.display(), target.display());
    if !written.lost.is_empty() {
        // The backup is as whole as the Turtle it is of, so it is kept; a
        // Turtle that lost a file would otherwise never be backed up again.
        eprintln!(
            "The data directory itself lacks {} of the files its database names, so the backup lacks them too: {}.",
            written.lost.len(),
            written.lost.join(", ")
        );
    }
    Ok(())
}

/// Writes a backup of the Turtle in `data_dir` into `target`. Whenever it
/// refuses, `target` is left as it was. `after_database` is called each
/// time the database has been written, before its files are copied.
fn write(data_dir: &Path, target: &Path, after_database: &mut dyn FnMut()) -> Result<Written, String> {
    let db_path = store::existing_database_in(data_dir).ok_or_else(|| {
        format!(
            "There is no Turtle in {}. Set TURTLE_DATA to the data directory Turtle runs with.",
            data_dir.display()
        )
    })?;
    // Which files a database names is asked of its tables, and those of
    // another version may not be the ones this binary knows.
    store::ensure_up_to_date(&db_path).map_err(|error| format!("{error:#}"))?;
    let created = take(target)?;
    let written = fill(data_dir, &db_path, target, after_database);
    if written.is_err() {
        empty(target, created.as_deref());
    }
    written
}

/// Makes sure the backup gets a directory of its own, creating it and the
/// directories above it that are not there, and returns the outermost one it
/// created, if any.
fn take(target: &Path) -> Result<Option<PathBuf>, String> {
    match std::fs::read_dir(target) {
        Ok(mut entries) => match entries.next() {
            None => Ok(None),
            Some(_) => Err(format!(
                "{} holds files already. Give a directory that does not exist yet or is empty, so that a backup is never mixed with anything else.",
                target.display()
            )),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let outermost = target.ancestors().take_while(|directory| !directory.as_os_str().is_empty() && !directory.exists()).last();
            let outermost = outermost.unwrap_or(target).to_path_buf();
            std::fs::create_dir_all(target).map_err(|error| format!("Cannot create {}: {error}", target.display()))?;
            Ok(Some(outermost))
        }
        Err(error) => Err(format!("Cannot write a backup to {}: {error}", target.display())),
    }
}

/// Takes away what a backup that was refused has written.
fn empty(target: &Path, created: Option<&Path>) {
    let emptied = if let Some(outermost) = created {
        std::fs::remove_dir_all(outermost)
    } else {
        std::fs::read_dir(target).and_then(|entries| {
            for entry in entries {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    std::fs::remove_dir_all(entry.path())?;
                } else {
                    std::fs::remove_file(entry.path())?;
                }
            }
            Ok(())
        })
    };
    if let Err(error) = emptied {
        eprintln!("Remove what is left in {} yourself: {error}", target.display());
    }
}

fn fill(data_dir: &Path, db_path: &Path, target: &Path, after_database: &mut dyn FnMut()) -> Result<Written, String> {
    let cannot_write = |error: &dyn std::fmt::Display| format!("Cannot write the backup to {}: {error}", target.display());
    let database = store::database_in(target).map_err(|error| cannot_write(&format!("{error:#}")))?;
    // The database gets its name last: a directory with a `turtle.db` is a
    // whole backup, and one that was interrupted has none.
    let partial = database.with_extension("db.partial");
    let mut copied: BTreeSet<StoredFile> = BTreeSet::new();
    let mut missing_before: BTreeSet<StoredFile> = BTreeSet::new();
    for _ in 0..TRIES {
        // Turtle removes a file once no row names it any more, and writes
        // one before a row names it (ADR-0009). So whatever the database
        // written here names is in the data directory, unless it was
        // removed since.
        match std::fs::remove_file(&partial) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(cannot_write(&error)),
            _ => {}
        }
        // Files are stored by their content, so one found gone in the try
        // before may have been written again and removed again since:
        // only one that is still gone now, before this copy of the
        // database is made, can have been lost by the data directory.
        missing_before.retain(|(directory, hash)| !data_dir.join(directory).join(hash).exists());
        store::write_copy(db_path, &partial).map_err(|error| cannot_write(&format!("{error:#}")))?;
        let named = named_in(&partial).map_err(|error| cannot_write(&error))?;
        after_database();

        // What an earlier copy of the database named and this one does not
        // is no part of the backup.
        for (directory, hash) in copied.difference(&named) {
            std::fs::remove_file(target.join(directory).join(hash)).map_err(|error| cannot_write(&error))?;
        }
        copied.retain(|file| named.contains(file));
        let mut missing = BTreeSet::new();
        for file in named {
            if copied.contains(&file) {
                continue;
            }
            let (directory, hash) = &file;
            let to = target.join(directory);
            std::fs::create_dir_all(&to).map_err(|error| cannot_write(&error))?;
            match std::fs::copy(data_dir.join(directory).join(hash), to.join(hash)) {
                Ok(_) => copied.insert(file),
                Err(error) if error.kind() == ErrorKind::NotFound => missing.insert(file),
                Err(error) => return Err(cannot_write(&format!("copying {directory}/{hash}: {error}"))),
            };
        }
        // A file that was gone before this copy of the database was made,
        // and that the copy still names, was not removed by Turtle
        // meanwhile: the data directory has lost it. Anything else that is
        // missing was removed since the copy was made, so a newer one is
        // needed.
        if missing.is_subset(&missing_before) {
            for (directory, _) in STORED_FILES {
                // Only one left empty by a file that is no part any more goes.
                let _ = std::fs::remove_dir(target.join(directory));
            }
            copy_if_there(&data_dir.join(crate::operator_commands::LOG_FILE), &target.join(crate::operator_commands::LOG_FILE))
                .map_err(|error| cannot_write(&error))?;
            std::fs::rename(&partial, &database).map_err(|error| cannot_write(&error))?;
            let lost = missing.into_iter().map(|(directory, hash)| format!("{directory}/{hash}")).collect();
            return Ok(Written { files: copied.len(), lost });
        }
        missing_before = missing;
    }
    Err(format!(
        "Files were removed from this Turtle while the backup was written, {TRIES} times in a row, so each time the backup would have lacked a file its database names. Nothing was written to {}. Run the command again.",
        target.display()
    ))
}

/// The files a copy of the database names.
fn named_in(database: &Path) -> rusqlite::Result<BTreeSet<StoredFile>> {
    let db = rusqlite::Connection::open_with_flags(database, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut named = BTreeSet::new();
    for (directory, names) in STORED_FILES {
        let mut statement = db.prepare(names)?;
        for hash in statement.query_map([], |row| row.get::<_, String>(0))? {
            named.insert((directory, hash?));
        }
    }
    Ok(named)
}

fn copy_if_there(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::copy(from, to) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::{self, accounts, attachments, Principal};

    /// A Turtle running on a data directory, with a Page to attach files to.
    struct Running {
        dir: tempfile::TempDir,
        core: ops::Core,
        admin: Principal,
        page: String,
    }

    fn running() -> Running {
        let dir = tempfile::tempdir().unwrap();
        let db_path = store::database_in(dir.path()).unwrap();
        let core = ops::Core::open(&db_path).unwrap();
        let ada = accounts::create_first_account(
            &core,
            &Principal::Anonymous,
            accounts::NewAccount { name: "Ada".into(), email: "ada@example.org".into(), password: "correct horse battery".into() },
        )
        .unwrap()
        .output;
        let admin = Principal::Member { id: ada.id, workspace_admin: true, session: None, token: None };
        let area = ops::areas::create_area(&core, &admin, ops::areas::NewArea { name: "Engineering".into() }).unwrap().output;
        let entry = ops::tree::NewEntry { area_id: area.id, parent_id: None, title: "Runbook".into() };
        let page = ops::tree::create_page(&core, &admin, entry.into()).unwrap().output.id;
        Running { dir, core, admin, page }
    }

    impl Running {
        /// Attaches a file holding `text` and returns the Attachment's ID.
        fn attach(&self, text: &str) -> String {
            use base64::Engine;
            let content = base64::engine::general_purpose::STANDARD.encode(text);
            let input = attachments::NewAttachment { page_id: self.page.clone(), name: format!("{text}.txt"), content };
            attachments::attach_file(&self.core, &self.admin, input).unwrap().output.id
        }

        fn remove(&self, attachment_id: &str) {
            attachments::remove_attachment(&self.core, &self.admin, attachments::AttachmentId { id: attachment_id.into() }).unwrap();
        }
    }

    /// The names of what lies in a directory, in order; nothing if it is not there.
    fn entries(dir: &Path) -> Vec<String> {
        let Ok(found) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut names: Vec<String> = found.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    /// What the files of a backup's Attachments hold, in order.
    fn attached_in(backup: &Path) -> Vec<String> {
        let mut texts: Vec<String> =
            entries(&backup.join("attachments")).iter().map(|name| std::fs::read_to_string(backup.join("attachments").join(name)).unwrap()).collect();
        texts.sort();
        texts
    }

    /// The names of the Attachments the database of a backup holds, with
    /// whether the backup has the file of each.
    fn attachments_of(backup: &Path) -> Vec<(String, bool)> {
        let db = rusqlite::Connection::open(backup.join("turtle.db")).unwrap();
        let mut statement = db.prepare("SELECT name, content_hash FROM attachments ORDER BY name").unwrap();
        let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))).unwrap();
        rows.map(|row| row.unwrap()).map(|(name, hash)| (name, backup.join("attachments").join(hash).is_file())).collect()
    }

    #[test]
    fn an_attachment_removed_and_one_added_while_a_backup_is_written_leave_it_whole() {
        let turtle = running();
        let stays = turtle.attach("stays");
        let goes = turtle.attach("goes");
        let parent = tempfile::tempdir().unwrap();
        let backup = parent.path().join("backup");

        // Between the first writing of the database and the copying of its files.
        let mut times_written = 0;
        let written = write(turtle.dir.path(), &backup, &mut || {
            times_written += 1;
            if times_written == 1 {
                turtle.remove(&goes);
                turtle.attach("comes");
            }
        })
        .unwrap();

        assert_eq!(times_written, 2, "the database first written named a file that was gone, so it was written again");
        assert_eq!(written, Written { files: 2, lost: vec![] });
        assert_eq!(attachments_of(&backup), [("comes.txt".to_string(), true), ("stays.txt".to_string(), true)]);
        assert_eq!(attached_in(&backup), ["comes", "stays"], "the files the database names and no others");
        assert_eq!(entries(&backup), ["attachments", "turtle.db"]);
        let _ = stays;
    }

    #[test]
    fn a_file_copied_for_an_earlier_state_of_the_database_is_no_part_of_the_backup_once_no_row_names_it() {
        let turtle = running();
        let copied = turtle.attach("copied");
        let found_gone = turtle.attach("found gone");
        let parent = tempfile::tempdir().unwrap();
        let backup = parent.path().join("backup");

        let mut times_written = 0;
        let written = write(turtle.dir.path(), &backup, &mut || {
            times_written += 1;
            if times_written == 1 {
                turtle.remove(&found_gone);
                // An Attachment whose file Turtle could not remove with it
                // (ADR-0009): the database first written names the file and
                // it is there to copy, the second names it no more.
                turtle.core.db().execute("DELETE FROM attachments WHERE id = ?1", [&copied]).unwrap();
            }
        })
        .unwrap();

        assert_eq!((times_written, written), (2, Written { files: 0, lost: vec![] }));
        assert_eq!(attachments_of(&backup), []);
        assert_eq!(entries(&backup), ["turtle.db"]);
    }

    #[test]
    fn a_backup_that_files_are_removed_under_again_and_again_is_refused_and_leaves_nothing() {
        let turtle = running();
        let parent = tempfile::tempdir().unwrap();
        let created = parent.path().join("2026").join("backup");
        let there = tempfile::tempdir().unwrap();
        for target in [created.as_path(), there.path()] {
            let mut last = turtle.attach("first");
            let mut times_written = 0;
            let refused = write(turtle.dir.path(), target, &mut || {
                times_written += 1;
                turtle.remove(&last);
                last = turtle.attach(&format!("number {times_written}"));
            })
            .unwrap_err();

            assert_eq!(times_written, TRIES);
            assert!(refused.contains("Nothing was written") && refused.contains("Run the command again."), "{refused}");
            turtle.remove(&last);
        }
        assert_eq!(entries(parent.path()), Vec::<String>::new(), "the directories made for the backup go with it");
        assert_eq!(entries(there.path()), Vec::<String>::new(), "one that was there is empty again");
    }

    #[test]
    fn a_file_the_data_directory_has_lost_is_named_and_the_rest_is_backed_up() {
        let turtle = running();
        turtle.attach("kept");
        let lost = turtle.attach("lost");
        let hash: String = turtle.core.db().query_row("SELECT content_hash FROM attachments WHERE id = ?1", [&lost], |row| row.get(0)).unwrap();
        std::fs::remove_file(turtle.dir.path().join("attachments").join(&hash)).unwrap();
        let parent = tempfile::tempdir().unwrap();
        let backup = parent.path().join("backup");

        let written = write(turtle.dir.path(), &backup, &mut || {}).unwrap();

        assert_eq!(written, Written { files: 1, lost: vec![format!("attachments/{hash}")] });
        assert_eq!(attachments_of(&backup), [("kept.txt".to_string(), true), ("lost.txt".to_string(), false)]);
    }

    #[test]
    fn every_file_the_database_names_is_in_a_backup_and_nothing_that_can_be_made_again() {
        let turtle = running();
        turtle.attach("attached");
        let data = turtle.dir.path();
        {
            // As Turtle stores a font, a PDF Style's logo and a Profile
            // picture (ADR-0009): the row names the file by its hash.
            let db = turtle.core.db();
            db.execute("INSERT INTO fonts (id, family, weight, italic, file_name, content_hash, uploaded_at) VALUES ('f1', 'Lato', 400, 0, 'Lato.ttf', 'font-hash', 0)", [])
                .unwrap();
            db.execute("UPDATE pdf_styles SET logo_name = 'logo.png', logo_format = 'png', logo_hash = 'logo-hash'", []).unwrap();
            db.execute("UPDATE members SET picture_hash = 'picture-hash'", []).unwrap();
        }
        for (directory, name) in [("fonts", "font-hash"), ("pdf-logos", "logo-hash"), ("profile-pictures", "picture-hash")] {
            std::fs::create_dir_all(data.join(directory)).unwrap();
            std::fs::write(data.join(directory).join(name), name).unwrap();
        }
        // What no row names: a file whose removal failed, an upload and a
        // download under way, and the copy kept before an update.
        std::fs::write(data.join("attachments/left-behind"), "").unwrap();
        for directory in ["uploads", "downloads"] {
            std::fs::create_dir_all(data.join(directory)).unwrap();
            std::fs::write(data.join(directory).join("under-way"), "").unwrap();
        }
        std::fs::write(store::copy_before_update_of(&data.join("turtle.db")), "").unwrap();
        std::fs::write(data.join("operator.log"), "2026-12-09 make-admin\n").unwrap();
        let parent = tempfile::tempdir().unwrap();
        let backup = parent.path().join("backup");

        let written = write(data, &backup, &mut || {}).unwrap();

        assert_eq!(written, Written { files: 4, lost: vec![] });
        assert_eq!(entries(&backup), ["attachments", "fonts", "operator.log", "pdf-logos", "profile-pictures", "turtle.db"]);
        assert_eq!(attached_in(&backup), ["attached"]);
        assert_eq!(entries(&backup.join("fonts")), ["font-hash"]);
        assert_eq!(entries(&backup.join("pdf-logos")), ["logo-hash"]);
        assert_eq!(entries(&backup.join("profile-pictures")), ["picture-hash"]);
        assert_eq!(std::fs::read_to_string(backup.join("operator.log")).unwrap(), "2026-12-09 make-admin\n");
        // A backup is itself a Turtle that can be backed up, which is how one is copied.
        let copy = parent.path().join("copy");
        assert_eq!(write(&backup, &copy, &mut || {}).unwrap(), Written { files: 4, lost: vec![] });
        assert_eq!(entries(&copy), entries(&backup));
    }

    #[test]
    fn a_backup_changes_nothing_in_the_data_directory_of_a_stopped_turtle() {
        let turtle = running();
        turtle.attach("attached");
        let Running { dir, core, .. } = turtle;
        drop(core);
        let before = entries(dir.path());
        let parent = tempfile::tempdir().unwrap();

        write(dir.path(), &parent.path().join("backup"), &mut || {}).unwrap();

        assert_eq!(entries(dir.path()), before);
    }

    #[test]
    fn a_database_of_another_version_of_turtle_is_not_backed_up_by_this_one() {
        let turtle = running();
        turtle.core.db().pragma_update(None, "user_version", 1).unwrap();
        let parent = tempfile::tempdir().unwrap();
        let backup = parent.path().join("backup");

        let refused = write(turtle.dir.path(), &backup, &mut || {}).unwrap_err();

        assert!(refused.contains("another version of Turtle"), "{refused}");
        assert!(!backup.exists());
    }

    #[test]
    fn something_that_is_no_directory_is_refused() {
        let turtle = running();
        let parent = tempfile::tempdir().unwrap();
        let file = parent.path().join("backup.tar");
        std::fs::write(&file, "mine").unwrap();

        let refused = write(turtle.dir.path(), &file, &mut || {}).unwrap_err();

        assert!(refused.starts_with("Cannot write a backup to"), "{refused}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    }

    /// Every directory Turtle keeps beside the database is either in a
    /// backup or left out on purpose. Add a new one to `STORED_FILES`, with
    /// what names its files, or to `LEFT_OUT`.
    #[test]
    fn a_backup_knows_every_directory_turtle_keeps_beside_the_database() {
        let opening = include_str!("ops/mod.rs");
        let mut beside: Vec<&str> =
            opening.split("with_file_name(\"").skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
        beside.sort();
        beside.dedup();
        let mut known: Vec<&str> = STORED_FILES.iter().map(|(directory, _)| *directory).chain(LEFT_OUT).collect();
        known.sort();
        assert!(beside.len() >= 7, "ops/mod.rs no longer names the directories this way: {beside:?}");
        assert_eq!(beside, known);
    }
}
