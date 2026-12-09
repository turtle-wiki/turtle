//! The commands whoever runs the server gives the `turtle` binary to get
//! back in when no Workspace Admin can sign in (`ops::operator`). Each works
//! on the data directory while Turtle runs on it, changes only what it says,
//! prints one line saying what it did and keeps that line in `operator.log`
//! in the data directory, so it can be seen that it happened.

use crate::ops;
use crate::settings::Settings;
use std::io::Write;
use std::path::Path;

/// The log beside the database that keeps what was done from the command line.
pub const LOG_FILE: &str = "operator.log";

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    ResetPassword { email: String },
    AllowPasswordSignIn,
    MakeAdmin { email: String },
}

const RESET_PASSWORD: &str = "reset-password";
const ALLOW_PASSWORD_SIGN_IN: &str = "allow-password-sign-in";
const MAKE_ADMIN: &str = "make-admin";

/// Whether the first argument names one of these commands.
pub fn is_command(name: &str) -> bool {
    [RESET_PASSWORD, ALLOW_PASSWORD_SIGN_IN, MAKE_ADMIN].contains(&name)
}

/// Runs the command the arguments after the program's name give, on the
/// Turtle the environment's settings name. Says why when it does nothing.
pub fn run(args: &[String]) -> Result<(), String> {
    let command = parse(args)?;
    let settings = Settings::from_environment().map_err(|error| format!("{error:#}"))?;
    run_on(settings, &command)
}

fn parse(args: &[String]) -> Result<Command, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [RESET_PASSWORD, email] => Ok(Command::ResetPassword { email: email.to_string() }),
        // Never a password: it would stay in the shell's history and show
        // in the list of processes.
        [RESET_PASSWORD, ..] => Err(format!(
            "Use: turtle {RESET_PASSWORD} <email address>. The new password is set through the link it prints, never on the command line."
        )),
        [ALLOW_PASSWORD_SIGN_IN] => Ok(Command::AllowPasswordSignIn),
        [ALLOW_PASSWORD_SIGN_IN, ..] => Err(format!("Use: turtle {ALLOW_PASSWORD_SIGN_IN}, with nothing after it.")),
        [MAKE_ADMIN, email] => Ok(Command::MakeAdmin { email: email.to_string() }),
        [MAKE_ADMIN, ..] => Err(format!("Use: turtle {MAKE_ADMIN} <email address>.")),
        _ => Err(format!("Use: turtle {RESET_PASSWORD}, {ALLOW_PASSWORD_SIGN_IN} or {MAKE_ADMIN}.")),
    }
}

fn run_on(settings: Settings, command: &Command) -> Result<(), String> {
    let data_dir = settings.data_dir.as_path();
    // A new, empty Turtle here would not let anyone back into the real one.
    let db_path = crate::store::existing_database_in(data_dir).ok_or_else(|| {
        format!(
            "There is no Turtle in {}. Set TURTLE_DATA to the data directory Turtle runs with.",
            data_dir.display()
        )
    })?;
    let mut core = ops::Core::open_beside_turtle(&db_path).map_err(|error| format!("Cannot open {}: {error:#}", db_path.display()))?;
    core.set_public_url(settings.public_url);
    core.set_identity_provider(settings.oidc.as_ref().map(crate::oidc::OidcSettings::for_ops));
    core.set_demo(settings.demo);
    let (name, done) = match command {
        Command::ResetPassword { email } => (RESET_PASSWORD, ops::operator::reset_password(&core, email)),
        Command::AllowPasswordSignIn => (ALLOW_PASSWORD_SIGN_IN, ops::operator::allow_password_sign_in(&core)),
        Command::MakeAdmin { email } => (MAKE_ADMIN, ops::operator::make_admin(&core, email)),
    };
    let done = done.map_err(|refused| refused.message().to_string())?;
    let line = ops::operator::log_line(core.now(), name, &done);
    println!("{line}");
    if let Some(link) = &done.link {
        tell_link(link);
    }
    keep_in_log(data_dir, &line).map_err(|error| format!("This was done, but could not be noted in {LOG_FILE}: {error}"))
}

fn tell_link(link: &str) {
    let hours = ops::members::PASSWORD_RESET_LIFETIME / 3600;
    println!("Pass this link on to them. It works once, for {hours} hours:");
    if link.starts_with('/') {
        println!("(Put it after the address Turtle is reached at, or set TURTLE_PUBLIC_URL to have it whole.)");
    }
    println!("{link}");
}

fn keep_in_log(data_dir: &Path, line: &str) -> std::io::Result<()> {
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(data_dir.join(LOG_FILE))?;
    writeln!(log, "{line}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::{accounts, Principal};

    fn args(written: &[&str]) -> Vec<String> {
        written.iter().map(|arg| arg.to_string()).collect()
    }

    fn settings(data_dir: &Path) -> Settings {
        Settings { data_dir: data_dir.to_path_buf(), public_url: None, demo: None, oidc: None }
    }

    #[test]
    fn a_password_is_never_taken_as_an_argument() {
        assert_eq!(parse(&args(&["reset-password", "ada@example.org"])), Ok(Command::ResetPassword { email: "ada@example.org".into() }));
        let refused = parse(&args(&["reset-password", "ada@example.org", "new password"])).unwrap_err();
        assert!(refused.contains("never on the command line"), "{refused}");
        assert!(parse(&args(&["reset-password"])).is_err());
        assert_eq!(parse(&args(&["allow-password-sign-in"])), Ok(Command::AllowPasswordSignIn));
        assert!(parse(&args(&["allow-password-sign-in", "yes"])).is_err());
        assert_eq!(parse(&args(&["make-admin", "grace@example.org"])), Ok(Command::MakeAdmin { email: "grace@example.org".into() }));
        assert!(parse(&args(&["make-admin"])).is_err());
    }

    #[test]
    fn a_command_works_while_turtle_runs_on_the_same_data_directory_and_is_logged() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = crate::store::database_in(dir.path()).unwrap();
        // Turtle itself, holding its search index and the database.
        let running = ops::Core::open(&db_path).unwrap();
        let ada = accounts::create_first_account(
            &running,
            &Principal::Anonymous,
            accounts::NewAccount { name: "Ada".into(), email: "ada@example.org".into(), password: "correct horse battery".into() },
        )
        .unwrap()
        .output;
        running
            .db()
            .execute(
                "INSERT INTO members (id, email, name, password_hash, workspace_admin, created_at) VALUES ('grace', 'grace@example.org', 'Grace', 'none', 0, 0)",
                [],
            )
            .unwrap();

        run_on(settings(dir.path()), &Command::MakeAdmin { email: "grace@example.org".into() }).unwrap();
        run_on(settings(dir.path()), &Command::ResetPassword { email: "ada@example.org".into() }).unwrap();

        let admin = Principal::Member { id: ada.id, workspace_admin: true, session: None, token: None };
        let members = ops::members::list_members(&running, &admin, accounts::Nothing {}).unwrap().output.members;
        assert!(members.iter().any(|member| member.email == "grace@example.org" && member.workspace_admin), "Turtle sees the change");
        let log = std::fs::read_to_string(dir.path().join("operator.log")).unwrap();
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 2, "{log}");
        assert!(lines[0].ends_with("Z make-admin: made grace@example.org Workspace Admin"), "{log}");
        assert!(lines[1].ends_with("Z reset-password: made a password reset link for ada@example.org"), "{log}");
        assert!(!log.contains("/reset-password/"), "the link is not kept: {log}");
    }

    #[test]
    fn a_data_directory_without_a_turtle_is_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let refused = run_on(settings(dir.path()), &Command::AllowPasswordSignIn).unwrap_err();
        assert!(refused.starts_with("There is no Turtle in"), "{refused}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing was created");
    }

    #[test]
    fn a_refusal_is_told_and_not_logged() {
        let dir = tempfile::tempdir().unwrap();
        ops::Core::open(&crate::store::database_in(dir.path()).unwrap()).unwrap();
        let refused = run_on(settings(dir.path()), &Command::MakeAdmin { email: "eve@example.org".into() }).unwrap_err();
        assert_eq!(refused, "No Member or Guest has the email address eve@example.org.");
        assert!(!dir.path().join("operator.log").exists());
    }
}
