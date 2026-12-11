//! The `git` program, as a Backup Target's run calls it: in a directory of
//! its own, with a fixed environment, so neither the server's Git settings
//! nor anything a Workspace Admin types can change what it does beyond the
//! repository it writes to.

use base64::Engine;
use std::path::Path;
use std::process::{Command, Output};

/// Who the commits are by. Nobody's own address: Turtle writes them.
const AUTHOR_NAME: &str = "Turtle";
const AUTHOR_EMAIL: &str = "turtle@localhost";

/// Settings Turtle's own environment passes on to `git`: the way out
/// through a proxy, and the certificates to trust, where the operator set
/// them. Nothing else of Turtle's environment reaches it.
const PASSED_ON: [&str; 9] =
    ["PATH", "HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "NO_PROXY", "no_proxy", "SSL_CERT_FILE", "GIT_SSL_CAINFO"];

/// Why `git` did not do what it was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The program is not installed where Turtle runs.
    NoGit,
    /// The repository refused the access token, or wanted one.
    AccessRefused,
    /// There is no repository at the address, or the token may not see it.
    NotFound,
    /// The branch moved on while the run wrote to it.
    BranchMoved,
    /// The host could not be reached.
    Unreachable,
    /// Anything else; Turtle's log has what `git` said.
    Other,
}

/// Where a run sends to, and how it signs in there.
pub struct Remote<'a> {
    pub address: &'a str,
    pub access_token: &'a str,
    /// Whether the address may be on Turtle's own disk.
    pub local: bool,
}

impl Remote<'_> {
    /// The settings that let `git` reach only this kind of address, and sign
    /// in there with the token, as an HTTP header in the environment: never
    /// on a command line, where other programs on the server could see it,
    /// and never in the address, which `git` may print.
    fn environment(&self) -> Vec<(String, String)> {
        let protocols = if self.local { "https:file" } else { "https" };
        let mut config = vec![
            // A connection that stalls ends the run instead of holding it.
            ("http.lowSpeedLimit".to_string(), "1000".to_string()),
            ("http.lowSpeedTime".to_string(), "60".to_string()),
        ];
        if !self.access_token.is_empty() {
            let user = user_in(self.address).unwrap_or("x-access-token");
            let pair = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{}", self.access_token));
            config.push(("http.extraHeader".to_string(), format!("Authorization: Basic {pair}")));
        }
        let mut environment = vec![
            ("GIT_ALLOW_PROTOCOL".to_string(), protocols.to_string()),
            ("GIT_CONFIG_COUNT".to_string(), config.len().to_string()),
        ];
        for (index, (key, value)) in config.into_iter().enumerate() {
            environment.push((format!("GIT_CONFIG_KEY_{index}"), key));
            environment.push((format!("GIT_CONFIG_VALUE_{index}"), value));
        }
        environment
    }
}

/// The user name in an address such as `https://oauth2@gitlab.example.org/…`.
fn user_in(address: &str) -> Option<&str> {
    let rest = address.strip_prefix("https://")?;
    let authority = rest.split('/').next()?;
    let (user, _) = authority.rsplit_once('@')?;
    Some(user).filter(|user| !user.is_empty())
}

/// A repository being written in `directory`, which a run makes for itself.
pub struct Work<'a> {
    directory: &'a Path,
    remote: Remote<'a>,
}

impl<'a> Work<'a> {
    /// Starts an empty repository in `directory`, which must exist.
    pub fn start(directory: &'a Path, remote: Remote<'a>) -> Result<Work<'a>, Failure> {
        let work = Work { directory, remote };
        work.git(&["init", "--quiet"], false)?;
        Ok(work)
    }

    /// Fetches the newest commit of `branch`, and gives its ID, or none
    /// when the repository has no such branch yet, as a new one has none.
    pub fn fetch(&self, branch: &str) -> Result<Option<String>, Failure> {
        let output = self.run(&["fetch", "--quiet", "--depth=1", "--no-tags", "--", self.remote.address, &format!("refs/heads/{branch}")], true)?;
        if output.status.success() {
            return Ok(Some(self.rev_parse("FETCH_HEAD")?));
        }
        let said = String::from_utf8_lossy(&output.stderr);
        if said.contains("couldn't find remote ref") {
            return Ok(None);
        }
        Err(failure_of(&said))
    }

    /// Takes in every file of the directory as the next commit's, after
    /// `parent` if there is one, and gives the commit's ID, or none when
    /// it would hold exactly what `parent` holds.
    pub fn commit(&self, parent: Option<&str>, message: &str) -> Result<Option<String>, Failure> {
        self.git(&["add", "--all", "--force", "."], false)?;
        let tree = String::from_utf8_lossy(&self.git(&["write-tree"], false)?.stdout).trim().to_string();
        if let Some(parent) = parent {
            if self.rev_parse(&format!("{parent}^{{tree}}"))? == tree {
                return Ok(None);
            }
        }
        let mut arguments = vec!["commit-tree", tree.as_str(), "-m", message];
        if let Some(parent) = parent {
            arguments.extend(["-p", parent]);
        }
        Ok(Some(String::from_utf8_lossy(&self.git(&arguments, false)?.stdout).trim().to_string()))
    }

    /// Makes `commit` the branch's newest, unless the branch moved on since
    /// it was fetched: never by force.
    pub fn push(&self, commit: &str, branch: &str) -> Result<(), Failure> {
        self.git(&["push", "--quiet", "--", self.remote.address, &format!("{commit}:refs/heads/{branch}")], true)?;
        Ok(())
    }

    fn rev_parse(&self, what: &str) -> Result<String, Failure> {
        Ok(String::from_utf8_lossy(&self.git(&["rev-parse", "--verify", "--quiet", what], false)?.stdout).trim().to_string())
    }

    /// Runs `git` and refuses what it could not do.
    fn git(&self, arguments: &[&str], remote: bool) -> Result<Output, Failure> {
        let output = self.run(arguments, remote)?;
        if output.status.success() {
            Ok(output)
        } else {
            let said = String::from_utf8_lossy(&output.stderr);
            eprintln!("A Backup Target's run failed: git {} said: {}", arguments.first().unwrap_or(&""), said.trim());
            Err(failure_of(&said))
        }
    }

    fn run(&self, arguments: &[&str], remote: bool) -> Result<Output, Failure> {
        let mut command = Command::new("git");
        command.current_dir(self.directory).args(arguments).env_clear();
        for name in PASSED_ON {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
            // No settings of the server's or of a user's, and no questions.
            .env("HOME", self.directory)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ASKPASS", "")
            .env("SSH_ASKPASS", "")
            // Its messages are read, so they are in English.
            .env("LC_ALL", "C")
            .env("GIT_AUTHOR_NAME", AUTHOR_NAME)
            .env("GIT_AUTHOR_EMAIL", AUTHOR_EMAIL)
            .env("GIT_COMMITTER_NAME", AUTHOR_NAME)
            .env("GIT_COMMITTER_EMAIL", AUTHOR_EMAIL);
        if remote {
            command.envs(self.remote.environment());
        } else {
            command.env("GIT_ALLOW_PROTOCOL", "");
        }
        command.output().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Failure::NoGit
            } else {
                eprintln!("A Backup Target's run could not start git: {error}");
                Failure::Other
            }
        })
    }
}

/// What `git` said, as a reason a person can act on. Its messages quote
/// the address and commit IDs, so an HTTP status counts only where `git`
/// names it as one, and the signs of a moved branch come first.
fn failure_of(said: &str) -> Failure {
    let said = said.to_lowercase();
    let any = |signs: &[&str]| signs.iter().any(|sign| said.contains(sign));
    if any(&["(fetch first)", "(non-fast-forward)", "! [rejected]", "(stale info)"]) {
        Failure::BranchMoved
    } else if any(&[
        "authentication failed",
        "remote rejected",
        "could not read username",
        "could not read password",
        "returned error: 401",
        "returned error: 403",
        "error: 401",
        "error: 403",
        "permission to",
        "permission denied",
        "access denied",
    ]) {
        Failure::AccessRefused
    } else if any(&["could not resolve host", "failed to connect", "connection refused", "timed out", "operation too slow", "network is unreachable"]) {
        Failure::Unreachable
    } else if any(&["not found", "does not appear to be a git repository", "does not exist"]) {
        Failure::NotFound
    } else {
        Failure::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_name_comes_from_the_address_if_it_has_one() {
        assert_eq!(user_in("https://oauth2@gitlab.example.org/team/wiki.git"), Some("oauth2"));
        assert_eq!(user_in("https://github.com/team/wiki.git"), None);
        assert_eq!(user_in("https://example.org/a@b"), None);
    }

    #[test]
    fn the_token_reaches_git_as_a_header_in_the_environment_only() {
        let remote = Remote { address: "https://github.com/team/wiki.git", access_token: "secret-token", local: false };
        let environment = remote.environment();
        let header = environment.iter().find(|(_, value)| value.starts_with("Authorization:")).map(|(_, value)| value.clone()).unwrap();
        // "x-access-token:secret-token", as HTTP Basic says.
        assert_eq!(header, "Authorization: Basic eC1hY2Nlc3MtdG9rZW46c2VjcmV0LXRva2Vu");
        assert!(environment.contains(&("GIT_ALLOW_PROTOCOL".into(), "https".into())));
    }

    #[test]
    fn what_git_says_becomes_a_reason() {
        assert_eq!(failure_of("fatal: Authentication failed for 'https://example.org/'"), Failure::AccessRefused);
        assert_eq!(failure_of("remote: Repository not found.\nfatal: repository 'https://x' not found"), Failure::NotFound);
        assert_eq!(failure_of(" ! [rejected]        abc -> main (fetch first)"), Failure::BranchMoved);
        assert_eq!(failure_of("fatal: unable to access 'https://x/': Could not resolve host: x"), Failure::Unreachable);
        assert_eq!(failure_of("fatal: something new"), Failure::Other);
        assert_eq!(failure_of("fatal: unable to access 'https://x/': The requested URL returned error: 403"), Failure::AccessRefused);
        assert_eq!(failure_of(" ! [remote rejected] abc -> main (pre-receive hook declined)"), Failure::AccessRefused);
    }

    #[test]
    fn a_number_in_an_address_or_commit_is_no_http_status() {
        let moved = " ! [rejected]        3e7e70e4da5403b1c2d4e5f60718293a4b5c6d7e -> main (fetch first)\n\
                     error: failed to push some refs to 'https://git.example.org/team/wiki-401.git'";
        assert_eq!(failure_of(moved), Failure::BranchMoved);
        let unresolved = "fatal: unable to access 'https://git.example.org/team/wiki-2403.git/': Could not resolve host: git.example.org";
        assert_eq!(failure_of(unresolved), Failure::Unreachable);
    }
}
