//! Failed attempts at signing in, at using single-use links and at
//! unlocking a Share Link with its password. Whoever
//! fails too often in a short time is turned away for a while, before their
//! attempt costs a slow password hash, so nobody can guess endlessly or keep
//! the server busy hashing.
//!
//! Attempts are counted in memory: a restart forgets them, which costs a
//! guesser no more than a short wait would.

use super::{Client, Core, OpError};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;

/// How long a failed attempt counts.
const WINDOW: i64 = 15 * 60;

/// Failures with one email address within the window before it is refused.
const EMAIL_LIMIT: usize = 5;

/// Failures from one client within the window before it is refused. Higher
/// than for an email address, since people in one office, or everyone when
/// a proxy hides their addresses, share one.
const CLIENT_LIMIT: usize = 20;

/// Wrong passwords for one Share Link from one client within the window
/// before that client is refused for that link. Counted per client, so a
/// guesser never keeps anyone else from entering the right password.
const SHARE_LINK_LIMIT: usize = 5;

/// Above this many counted things, those whose failures have all aged out
/// are dropped, so guessing with ever new addresses cannot fill the memory.
/// Once that leaves many, the next round waits until there are twice as
/// many, so it never runs on every attempt.
const PRUNE_ABOVE: usize = 10_000;

/// What failed attempts are counted against.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Counted {
    /// A normalized email address, whether or not a Member has it, so a
    /// refusal does not tell which addresses have an account.
    Email(String),
    /// The address a request came from, as `network_of` counts it.
    Client(IpAddr),
    /// A Share Link's password, entered from one client, or from any whose
    /// address is not known.
    ShareLink { link_id: String, client: Option<IpAddr> },
}

impl Counted {
    fn client(address: IpAddr) -> Counted {
        Counted::Client(network_of(address))
    }

    fn limit(&self) -> usize {
        match self {
            Counted::Email(_) => EMAIL_LIMIT,
            Counted::Client(_) => CLIENT_LIMIT,
            Counted::ShareLink { .. } => SHARE_LINK_LIMIT,
        }
    }
}

/// The address a client is counted by. An IPv6 client is counted by its /64
/// network, as anyone with one address has the whole network.
fn network_of(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6((u128::from(v6) & !((1u128 << 64) - 1)).into()),
        },
        v4 => v4,
    }
}

/// The failed attempts of the last window, by what they count against.
#[derive(Default)]
pub struct Attempts {
    counts: Mutex<Counts>,
}

#[derive(Default)]
struct Counts {
    failed: HashMap<Counted, Vec<i64>>,
    /// How many counted things there may be before the next pruning.
    prune_above: usize,
}

/// An attempt under way. It counts as failed from the start, so attempts
/// made at the same time cannot all slip under the limit, and stops
/// counting once it `succeeded`.
#[must_use]
pub struct Attempt<'a> {
    attempts: &'a Attempts,
    at: i64,
    counted: Vec<Counted>,
}

impl Attempt<'_> {
    /// A successful attempt is no failure.
    pub fn succeeded(self) {
        let failed = &mut self.attempts.counts.lock().unwrap().failed;
        for counted in &self.counted {
            if let Some(times) = failed.get_mut(counted) {
                if let Some(position) = times.iter().position(|time| *time == self.at) {
                    times.remove(position);
                }
            }
        }
    }
}

/// Starts an attempt from `client`, at signing in with `email` or, without
/// one, at using a single-use link. Refused, before anything slow happens,
/// while the client or the email address has failed too often lately.
pub fn begin<'a>(core: &'a Core, client: Client, email: Option<&str>) -> Result<Attempt<'a>, OpError> {
    let counted: Vec<Counted> = email
        .map(|email| Counted::Email(super::accounts::normalize_email(email)))
        .into_iter()
        .chain(client.map(Counted::client))
        .collect();
    begin_counting(core, counted)
}

/// Starts an attempt from `client` at unlocking the Share Link `link_id`
/// with its password, refused while that client has failed too often lately,
/// at that link or at anything.
pub fn begin_unlocking<'a>(core: &'a Core, client: Client, link_id: &str) -> Result<Attempt<'a>, OpError> {
    let at_link = Counted::ShareLink { link_id: link_id.to_string(), client: client.map(network_of) };
    let counted = std::iter::once(at_link).chain(client.map(Counted::client)).collect();
    begin_counting(core, counted)
}

fn begin_counting(core: &Core, counted: Vec<Counted>) -> Result<Attempt<'_>, OpError> {
    let attempts = core.attempts();
    let now = core.now();
    let mut counts = attempts.counts.lock().unwrap();
    if counts.failed.len() > counts.prune_above.max(PRUNE_ABOVE) {
        counts.failed.retain(|_, times| times.iter().any(|time| *time > now - WINDOW));
        counts.prune_above = counts.failed.len() * 2;
    }
    let failed = &mut counts.failed;
    // When every one over its limit has had enough failures age out.
    let mut free_at = None;
    for counted in &counted {
        let times = failed.entry(counted.clone()).or_default();
        times.retain(|time| *time > now - WINDOW);
        if times.len() >= counted.limit() {
            let frees = times[times.len() - counted.limit()] + WINDOW;
            free_at = free_at.max(Some(frees));
        }
    }
    if let Some(free_at) = free_at {
        return Err(too_many(free_at - now));
    }
    for counted in &counted {
        failed.get_mut(counted).expect("entered above").push(now);
    }
    Ok(Attempt {
        attempts,
        at: now,
        counted,
    })
}

fn too_many(seconds: i64) -> OpError {
    let minutes = (seconds + 59) / 60;
    OpError::NotPermitted(if minutes == 1 {
        "Too many attempts failed. Try again in 1 minute.".to_string()
    } else {
        format!("Too many attempts failed. Try again in {minutes} minutes.")
    })
}
