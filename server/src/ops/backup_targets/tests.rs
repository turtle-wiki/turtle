//! Backup Targets, against bare repositories on the test's own disk: no
//! test reaches the network.

use super::*;
use crate::ops::areas::NewArea;
use crate::ops::content::NewContent;
use crate::ops::testing::{fresh, member, TestCore};
use crate::ops::tree::{NewEntry, NewPage};
use std::path::PathBuf;
use std::process::Command;

/// A bare repository in a directory of its own, as a Git host keeps one.
struct Repository {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

impl Repository {
    fn new() -> Repository {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.git");
        git(dir.path(), &["init", "--quiet", "--bare", "backup.git"]);
        Repository { _dir: dir, path }
    }

    fn address(&self) -> String {
        self.path.to_str().unwrap().to_string()
    }

    /// The newest commit of a branch, if it has one.
    fn head(&self, branch: &str) -> Option<String> {
        let output = Command::new("git").current_dir(&self.path).args(["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).output().unwrap();
        output.status.success().then(|| String::from_utf8(output.stdout).unwrap().trim().to_string())
    }

    /// Every file of the branch's newest commit.
    fn files(&self, branch: &str) -> Vec<String> {
        let listed = git(&self.path, &["ls-tree", "-r", "--name-only", branch]);
        listed.lines().map(str::to_string).collect()
    }

    fn file(&self, branch: &str, path: &str) -> String {
        git(&self.path, &["show", &format!("{branch}:{path}")])
    }

    fn parent_of(&self, commit: &str) -> String {
        git(&self.path, &["rev-parse", &format!("{commit}^")]).trim().to_string()
    }
}

fn git(directory: &std::path::Path, arguments: &[&str]) -> String {
    let output = Command::new("git").current_dir(directory).args(arguments).output().unwrap();
    assert!(output.status.success(), "git {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// A Turtle that may write to repositories on its own disk and keeps
/// access tokens, with a Workspace Admin.
fn turtle() -> (TestCore, Principal) {
    let mut core = fresh();
    core.core.set_local_repositories(true);
    core.core.set_secret_key(Some(crate::secret_key::tests::key(1)));
    let admin = member(&core, "Ada", true);
    (core, admin)
}

fn area(core: &Core, admin: &Principal, name: &str) -> String {
    areas::create_area(core, admin, NewArea { name: name.into() }).unwrap().output.id
}

fn page(core: &Core, admin: &Principal, area_id: &str, title: &str, markdown: &str) -> String {
    let entry = NewEntry { area_id: area_id.into(), parent_id: None, title: title.into() };
    crate::ops::tree::create_page(core, admin, NewPage { entry, markdown: Some(markdown.into()), template_id: None }).unwrap().output.id
}

fn target(core: &Core, admin: &Principal, repository: &Repository) -> BackupTarget {
    let input = GitBackupTarget { address: repository.address(), branch: None, access_token: None };
    set_git_backup_target(core, admin, input).unwrap().output
}

fn back_up(core: &Core, admin: &Principal, target: &BackupTarget) -> BackupRun {
    back_up_now(core, admin, BackupTargetId { id: target.id.clone() }).unwrap().output.last_run.unwrap()
}

#[test]
fn a_run_writes_every_area_but_the_personal_ones_as_its_export() {
    let (core, admin) = turtle();
    let handbook = area(&core, &admin, "Handbook");
    page(&core, &admin, &handbook, "Onboarding", "Welcome aboard.");
    let notes = area(&core, &admin, "Team: notes");
    page(&core, &admin, &notes, "Retro", "What went well.");
    let personal = crate::ops::testing::personal_area(&core, &admin);
    page(&core, &admin, &personal, "Private", "Only mine.");
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);

    let run = back_up(&core, &admin, &target);

    assert_eq!(run.outcome, BackupOutcome::Pushed);
    assert_eq!(run.commit, repository.head("main"));
    // One directory per Area, named as an Export names files, each holding
    // that Area's Export.
    assert_eq!(repository.files("main"), ["Handbook/Onboarding.md", "Team- notes/Retro.md"]);
    let onboarding = repository.file("main", "Handbook/Onboarding.md");
    assert!(onboarding.contains("\ntitle: \"Onboarding\"\n"), "{onboarding}");
    assert!(onboarding.ends_with("Welcome aboard.\n"), "{onboarding}");
}

#[test]
fn a_run_with_nothing_changed_pushes_nothing_and_a_change_is_one_commit() {
    let (core, admin) = turtle();
    let handbook = area(&core, &admin, "Handbook");
    let onboarding = page(&core, &admin, &handbook, "Onboarding", "Welcome aboard.");
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    let first = back_up(&core, &admin, &target).commit.unwrap();

    let again = back_up(&core, &admin, &target);
    assert_eq!(again.outcome, BackupOutcome::Unchanged);
    assert_eq!(again.commit.as_deref(), Some(first.as_str()));
    assert_eq!(repository.head("main").as_deref(), Some(first.as_str()));

    crate::ops::content::replace_page(&core, &admin, NewContent { page_id: onboarding, markdown: "Welcome, all.".into() }).unwrap();
    let changed = back_up(&core, &admin, &target);
    assert_eq!(changed.outcome, BackupOutcome::Pushed);
    let second = changed.commit.unwrap();
    assert_eq!(repository.parent_of(&second), first);
    assert!(repository.file("main", "Handbook/Onboarding.md").ends_with("Welcome, all.\n"));
}

#[test]
fn a_run_replaces_what_else_the_branch_held_and_writes_to_the_branch_given() {
    let (core, admin) = turtle();
    let handbook = area(&core, &admin, "Handbook");
    page(&core, &admin, &handbook, "Onboarding", "Welcome aboard.");
    let repository = Repository::new();
    let input = GitBackupTarget { address: repository.address(), branch: Some("turtle/backup".into()), access_token: None };
    let target = set_git_backup_target(&core, &admin, input).unwrap().output;
    back_up(&core, &admin, &target);
    // An Area removed since is gone from the next commit.
    let gone = area(&core, &admin, "Gone soon");
    page(&core, &admin, &gone, "Draft", "Soon gone.");
    back_up(&core, &admin, &target);
    assert_eq!(repository.files("turtle/backup"), ["Gone soon/Draft.md", "Handbook/Onboarding.md"]);
    crate::ops::trash::delete_area(&core, &admin, crate::ops::areas::AreaId { id: gone }).unwrap();

    assert_eq!(back_up(&core, &admin, &target).outcome, BackupOutcome::Pushed);
    assert_eq!(repository.files("turtle/backup"), ["Handbook/Onboarding.md"]);
    assert_eq!(repository.head("main"), None);
}

#[test]
fn a_refused_push_is_kept_as_the_outcome_and_leaves_the_branch_as_it_was() {
    let (core, admin) = turtle();
    let handbook = area(&core, &admin, "Handbook");
    let onboarding = page(&core, &admin, &handbook, "Onboarding", "Welcome aboard.");
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    let first = back_up(&core, &admin, &target).commit.unwrap();
    // The host refuses every push from now on, as a protected branch would.
    let hook = repository.path.join("hooks/pre-receive");
    std::fs::write(&hook, "#!/bin/sh\necho 'protected branch' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755)).unwrap();
    crate::ops::content::replace_page(&core, &admin, NewContent { page_id: onboarding, markdown: "Changed.".into() }).unwrap();

    let refused = back_up(&core, &admin, &target);

    assert_eq!(refused.outcome, BackupOutcome::AccessRefused);
    assert_eq!(refused.commit, None);
    assert_eq!(repository.head("main"), Some(first));
    assert!(!core.backup_work_dir.exists(), "a run leaves nothing behind");
}

#[test]
fn a_run_into_no_repository_says_so() {
    let (core, admin) = turtle();
    let missing = tempfile::tempdir().unwrap();
    let address = missing.path().join("nothing.git").to_str().unwrap().to_string();
    let target = set_git_backup_target(&core, &admin, GitBackupTarget { address, branch: None, access_token: None }).unwrap().output;
    assert_eq!(back_up(&core, &admin, &target).outcome, BackupOutcome::NotFound);
}

#[test]
fn a_run_reads_as_whoever_set_it_up_only_while_they_are_workspace_admin() {
    let (core, admin) = turtle();
    let other = member(&core, "Grace", true);
    area(&core, &admin, "Handbook");
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    core.db().execute("UPDATE members SET workspace_admin = 0 WHERE id = 'member-ada'", []).unwrap();

    let run = back_up(&core, &other, &target);

    assert_eq!(run.outcome, BackupOutcome::SetByNoAdmin);
    assert_eq!(repository.head("main"), None);
    // Setting it up again makes it read as whoever did.
    let again = set_git_backup_target(&core, &other, GitBackupTarget { address: repository.address(), branch: None, access_token: None }).unwrap().output;
    assert_eq!(again.set_by, "Grace");
    assert_eq!(back_up(&core, &other, &again).outcome, BackupOutcome::Pushed);
}

#[test]
fn setting_up_another_repository_or_reader_starts_afresh() {
    let (core, admin) = turtle();
    area(&core, &admin, "Handbook");
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    back_up(&core, &admin, &target);

    // Saving it unchanged keeps the last run.
    let same = set_git_backup_target(&core, &admin, GitBackupTarget { address: repository.address(), branch: None, access_token: None }).unwrap().output;
    assert!(same.last_run.is_some());

    core.advance(60);
    let other = Repository::new();
    let moved = set_git_backup_target(&core, &admin, GitBackupTarget { address: other.address(), branch: None, access_token: None }).unwrap().output;
    assert!(moved.last_run.is_none(), "{moved:?}");
    assert_eq!(moved.next_run_at, moved.set_at + RUN_EVERY);
}

#[test]
fn a_target_is_run_by_itself_a_day_after_its_last_run() {
    let (core, admin) = turtle();
    area(&core, &admin, "Handbook");
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    assert_eq!(target.next_run_at, target.set_at + RUN_EVERY);

    core.advance(RUN_EVERY - 1);
    run_due(&core).unwrap();
    assert_eq!(repository.head("main"), None);

    core.advance(1);
    run_due(&core).unwrap();
    let listed = list_backup_targets(&core, &admin, Nothing {}).unwrap().output.targets;
    let run = listed[0].last_run.clone().unwrap();
    assert_eq!(run.outcome, BackupOutcome::Pushed);
    assert_eq!(run.at, target.set_at + RUN_EVERY);
    assert_eq!(listed[0].next_run_at, run.at + RUN_EVERY);
}

#[test]
fn only_one_run_happens_at_a_time() {
    let (core, admin) = turtle();
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    let _running = core.backup_running.lock().unwrap();
    let refused = back_up_now(&core, &admin, BackupTargetId { id: target.id }).unwrap_err();
    assert!(matches!(refused, OpError::Conflict(_)), "{refused:?}");
}

#[test]
fn a_run_that_panicked_does_not_stop_later_runs() {
    let (core, admin) = turtle();
    area(&core, &admin, "Handbook");
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    let panicked = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let _running = core.backup_running.lock().unwrap();
                panic!("a run panics");
            })
            .join()
    });
    assert!(panicked.is_err());
    assert!(core.backup_running.is_poisoned());

    assert_eq!(back_up(&core, &admin, &target).outcome, BackupOutcome::Pushed);
}

#[test]
fn the_access_token_is_kept_but_never_given_back() {
    let (core, admin) = turtle();
    let address = "https://github.com/team/wiki-backup.git".to_string();
    let set = set_git_backup_target(&core, &admin, GitBackupTarget { address: address.clone(), branch: None, access_token: Some("ghp_secret".into()) }).unwrap().output;
    assert!(set.has_access_token);
    assert_eq!(set.branch, "main");
    assert!(!serde_json::to_string(&set).unwrap().contains("ghp_secret"));

    // An empty token keeps it too.
    let kept = set_git_backup_target(&core, &admin, GitBackupTarget { address: address.clone(), branch: None, access_token: Some(" ".into()) }).unwrap().output;
    assert!(kept.has_access_token);

    // Changing the branch keeps it; a new address does not get it.
    let changed = set_git_backup_target(&core, &admin, GitBackupTarget { address: address.clone(), branch: Some("backup".into()), access_token: None }).unwrap().output;
    assert!(changed.has_access_token);
    assert_eq!(changed.id, set.id, "there is one Git target, changed in place");
    let moved = set_git_backup_target(&core, &admin, GitBackupTarget { address: "https://gitlab.com/team/wiki.git".into(), branch: None, access_token: None }).unwrap().output;
    assert!(!moved.has_access_token);
    let stored: String = core.db().query_row("SELECT sealed_access_token FROM backup_targets", [], |row| row.get(0)).unwrap();
    assert_eq!(stored, "");
}

#[test]
fn the_access_token_is_kept_sealed_with_the_secret_key() {
    let (core, admin) = turtle();
    let input = GitBackupTarget { address: "https://github.com/team/wiki.git".into(), branch: None, access_token: Some("ghp_secret".into()) };
    let target = set_git_backup_target(&core, &admin, input).unwrap().output;
    let stored: String = core.db().query_row("SELECT sealed_access_token FROM backup_targets", [], |row| row.get(0)).unwrap();
    assert!(!stored.contains("ghp_secret"), "{stored}");
    assert_eq!(crate::secret_key::tests::key(1).open(&stored, &target.id).as_deref(), Some("ghp_secret"));
}

#[test]
fn without_a_secret_key_no_access_token_is_kept_but_a_target_without_one_is() {
    let mut core = fresh();
    core.core.set_local_repositories(true);
    let admin = member(&core, "Ada", true);
    assert!(!list_backup_targets(&core, &admin, Nothing {}).unwrap().output.can_keep_access_token);
    let with_token = GitBackupTarget { address: "https://github.com/team/wiki.git".into(), branch: None, access_token: Some("ghp_secret".into()) };
    match set_git_backup_target(&core, &admin, with_token) {
        Err(OpError::InvalidInput(message)) => {
            assert_eq!(message, "Turtle can keep an access token only once whoever runs it sets TURTLE_SECRET_KEY. Ask them to set it.")
        }
        other => panic!("{other:?}"),
    }
    assert!(list_backup_targets(&core, &admin, Nothing {}).unwrap().output.targets.is_empty());
    area(&core, &admin, "Handbook");
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    assert_eq!(back_up(&core, &admin, &target).outcome, BackupOutcome::Pushed);
}

#[test]
fn a_token_saved_with_a_key_since_lost_or_changed_stops_the_run_until_it_is_entered_again() {
    let (mut core, admin) = turtle();
    area(&core, &admin, "Handbook");
    let repository = Repository::new();
    let input = GitBackupTarget { address: repository.address(), branch: None, access_token: Some("local-token".into()) };
    let target = set_git_backup_target(&core, &admin, input).unwrap().output;
    assert_eq!(secret_key_notice(&core).unwrap(), None);

    core.core.set_secret_key(Some(crate::secret_key::tests::key(2)));
    assert!(secret_key_notice(&core).unwrap().unwrap().contains("does not open with TURTLE_SECRET_KEY"));
    assert_eq!(back_up(&core, &admin, &target).outcome, BackupOutcome::TokenUnreadable);
    core.core.set_secret_key(None);
    assert_eq!(back_up(&core, &admin, &target).outcome, BackupOutcome::TokenUnreadable);
    assert!(secret_key_notice(&core).unwrap().unwrap().contains("TURTLE_SECRET_KEY is not set"));
    assert_eq!(repository.head("main"), None);

    // Entered again under the key there is now, the token opens.
    core.core.set_secret_key(Some(crate::secret_key::tests::key(2)));
    let again = GitBackupTarget { address: repository.address(), branch: None, access_token: Some("local-token".into()) };
    set_git_backup_target(&core, &admin, again).unwrap();
    assert_eq!(secret_key_notice(&core).unwrap(), None);
    assert_eq!(back_up(&core, &admin, &target).outcome, BackupOutcome::Pushed);
}

#[test]
fn only_a_workspace_admin_manages_backup_targets() {
    let (core, admin) = turtle();
    let ken = member(&core, "Ken", false);
    let repository = Repository::new();
    let target = target(&core, &admin, &repository);
    let refused = |result: Result<(), OpError>| assert!(matches!(result, Err(OpError::NotPermitted(_))), "{result:?}");
    refused(list_backup_targets(&core, &ken, Nothing {}).map(drop));
    refused(set_git_backup_target(&core, &ken, GitBackupTarget { address: repository.address(), branch: None, access_token: None }).map(drop));
    refused(back_up_now(&core, &ken, BackupTargetId { id: target.id.clone() }).map(drop));
    refused(remove_backup_target(&core, &ken, BackupTargetId { id: target.id.clone() }).map(drop));

    remove_backup_target(&core, &admin, BackupTargetId { id: target.id.clone() }).unwrap();
    assert!(list_backup_targets(&core, &admin, Nothing {}).unwrap().output.targets.is_empty());
    assert!(matches!(back_up_now(&core, &admin, BackupTargetId { id: target.id }), Err(OpError::NotFound(_))));
}

#[test]
fn only_https_addresses_are_taken_unless_local_repositories_are_allowed() {
    let core = fresh();
    let admin = member(&core, "Ada", true);
    let set = |address: &str, branch: Option<&str>| {
        set_git_backup_target(&core, &admin, GitBackupTarget { address: address.into(), branch: branch.map(str::to_string), access_token: None })
            .map(|reply| reply.output.address)
    };
    let invalid = |result: Result<String, OpError>| match result {
        Err(OpError::InvalidInput(message)) => message,
        other => panic!("{other:?}"),
    };
    assert_eq!(set(" https://github.com/team/wiki.git ", None).unwrap(), "https://github.com/team/wiki.git");
    assert_eq!(set("https://oauth2@gitlab.com/team/wiki.git", None).unwrap(), "https://oauth2@gitlab.com/team/wiki.git");
    for address in ["/srv/backup.git", "file:///srv/backup.git", "ssh://git@github.com/team/wiki.git", "git@github.com:team/wiki.git", "ext::sh%20-c%20touch", "http://example.org/wiki.git"] {
        assert_eq!(invalid(set(address, None)), "Enter an address that starts with https://.", "{address}");
    }
    assert_eq!(invalid(set("https://github.com", None)), "Enter the whole address of the repository, such as https://github.com/team/wiki-backup.git.");
    assert_eq!(invalid(set("https://me:ghp_x@github.com/team/wiki.git", None)), "Leave the token out of the address, and enter it as the access token.");
    for branch in ["", "-f", "a..b", "a b", "main.lock", "x/", "--upload-pack=x"] {
        invalid(set("https://github.com/team/wiki.git", Some(branch)));
    }
    assert!(set("https://github.com/team/wiki.git", Some("turtle/backup-2")).is_ok());
}

#[test]
fn outcomes_are_stored_and_read_back_as_they_were() {
    for outcome in [
        BackupOutcome::Pushed,
        BackupOutcome::Unchanged,
        BackupOutcome::AccessRefused,
        BackupOutcome::NotFound,
        BackupOutcome::BranchMoved,
        BackupOutcome::Unreachable,
        BackupOutcome::NoGit,
        BackupOutcome::SetByNoAdmin,
        BackupOutcome::TokenUnreadable,
        BackupOutcome::Failed,
    ] {
        assert_eq!(BackupOutcome::from_stored(outcome.stored()), outcome);
    }
}
