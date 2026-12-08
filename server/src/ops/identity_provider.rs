//! Signing in through the Workspace's Identity Provider over OpenID Connect
//! (ADR-0017). The provider only answers who someone is; Turtle keeps its
//! own accounts, sessions and Tokens. `crate::oidc` talks to the provider
//! and checks its ID tokens; who gets in is decided here, in `admit`.

use super::accounts::{random_hex, start_provider_session, valid_email, valid_name, Nothing};
use super::{Catalogue, Core, OpError, OpResult, Principal};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue
        .add(
            "get_sign_in_settings",
            "Says how people sign in: the Identity Provider, if one is set up, the email domains whose people become Members when they first sign in through it, and whether Members may sign in with a password. Only for a Workspace Admin.",
            get_sign_in_settings,
        )
        .changes = false;
    catalogue.add(
        "set_allowed_email_domains",
        "Sets the email domains whose people become Members the first time they sign in through the Identity Provider; none by default. Only for a Workspace Admin.",
        set_allowed_email_domains,
    );
    catalogue.add(
        "set_member_password_sign_in",
        "Turns password sign-in for Members on or off. Off, Members sign in only through the Identity Provider while Guests keep their passwords; it can be turned off only in a session started through the provider. Only for a Workspace Admin.",
        set_member_password_sign_in,
    );
    catalogue.add(
        "set_tokens_need_sign_in",
        "Sets after how many days without a sign-in through the Identity Provider a Member's Tokens and connected apps stop, so that someone the provider disabled loses them; without a number, they never stop. They work again once the Member signs in through the provider. Guests, Members who never signed in through the provider and standalone Agents are not affected. Only for a Workspace Admin.",
        set_tokens_need_sign_in,
    );
}

/// Where the web app sends the browser to sign in through the provider.
pub const START_PATH: &str = "/oidc/start";

/// How the Identity Provider is set up, as far as deciding who gets in
/// needs it. Its client secret stays with `crate::oidc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSettings {
    /// What the button says after "Sign in with".
    pub name: String,
    /// The provider's issuer, exactly as its ID tokens name it.
    pub issuer: String,
    /// Whether an email address in an ID token without `email_verified` is
    /// trusted, for a provider that never sends it but controls every
    /// address itself, such as a single-tenant Microsoft Entra ID.
    pub trust_email_without_verified: bool,
    /// The ID token claim that lists the groups someone is in at the
    /// provider, such as `groups`. Without it, no Group can be tied to the
    /// provider and signing in changes no Group.
    pub groups_claim: Option<String>,
}

/// What the sign-in screen is told about the Identity Provider.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OfferedProvider {
    /// What the button says after "Sign in with".
    pub name: String,
    /// The address, inside this Turtle, the browser is sent to in order to
    /// sign in through the provider. A `return_to` query parameter names
    /// the path to land on afterwards.
    pub start_address: String,
    /// Whether Members may also sign in with a password. Guests always may.
    pub member_password_sign_in: bool,
}

/// How people sign in, as a Workspace Admin sees it.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SignInSettings {
    /// The name of the Identity Provider, when one is set up. It is set up
    /// by whoever runs Turtle, not here.
    pub identity_provider: Option<String>,
    /// Lowercase email domains, such as `example.org`. Someone whose address
    /// the provider vouches for in one of them becomes a Member the first
    /// time they sign in through it.
    pub allowed_email_domains: Vec<String>,
    /// Whether Members may sign in with a password. Without an Identity
    /// Provider this is always true, whatever was set before.
    pub member_password_sign_in: bool,
    /// Whether the caller's own session was started through the provider,
    /// which turning password sign-in for Members off requires.
    pub signed_in_through_provider: bool,
    /// After how many days without a sign-in through the provider a
    /// Member's Tokens and connected apps stop, until they next sign in
    /// through it. Absent while they never stop, which is also so without
    /// an Identity Provider, whatever was set before.
    pub tokens_need_sign_in_days: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AllowedEmailDomains {
    /// Email domains such as `example.org`, without `@`. An empty list lets
    /// nobody in without an invitation.
    pub domains: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PasswordSignInSwitch {
    /// Whether Members may sign in with a password.
    pub on: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TokensNeedSignIn {
    /// After how many days without a sign-in through the Identity Provider
    /// a Member's Tokens and connected apps stop, from 1 to 3650. Absent
    /// lets them work however long ago the Member signed in.
    #[serde(default)]
    pub days: Option<u32>,
}

/// The most days that can be set: ten years, beyond which the rule would
/// stop nothing.
const MAX_DAYS_WITHOUT_SIGN_IN: u32 = 3650;

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

/// What the sign-in screen needs to offer the provider; nothing when none
/// is set up.
pub(super) fn offered(core: &Core, db: &Connection) -> rusqlite::Result<Option<OfferedProvider>> {
    let Some(provider) = core.identity_provider() else { return Ok(None) };
    Ok(Some(OfferedProvider {
        name: provider.name.clone(),
        start_address: START_PATH.into(),
        member_password_sign_in: member_password_sign_in(core, db)?,
    }))
}

/// Whether Members may sign in with a password: the one place that decides
/// it. Without an Identity Provider they always may, so a Workspace whose
/// provider is gone is not locked out. Guests always may.
pub(super) fn member_password_sign_in(core: &Core, db: &Connection) -> rusqlite::Result<bool> {
    if core.identity_provider().is_none() {
        return Ok(true);
    }
    stored_member_password_sign_in(db)
}

pub(super) fn stored_member_password_sign_in(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row("SELECT member_password_sign_in FROM workspace_settings", [], |row| row.get(0))
}

/// What whoever runs Turtle is told at start when password sign-in for
/// Members is off but no Identity Provider is set up, so they know why
/// Members sign in with passwords again.
pub fn password_sign_in_notice(core: &Core) -> Result<Option<&'static str>, OpError> {
    if core.identity_provider().is_some() || stored_member_password_sign_in(&core.db())? {
        return Ok(None);
    }
    Ok(Some(
        "Password sign-in for Members is turned off, but no Identity Provider is set up: everyone signs in with a password until one is.",
    ))
}

/// After how many days without a sign-in through the provider a Member's
/// Tokens stop: the one place that decides whether the rule holds. Without
/// an Identity Provider it does not, so a Workspace whose provider is gone
/// is not locked out of its Agents.
fn tokens_need_sign_in_days(core: &Core, db: &Connection) -> rusqlite::Result<Option<u32>> {
    if core.identity_provider().is_none() {
        return Ok(None);
    }
    stored_tokens_need_sign_in_days(db)
}

fn stored_tokens_need_sign_in_days(db: &Connection) -> rusqlite::Result<Option<u32>> {
    db.query_row("SELECT tokens_need_sign_in_days FROM workspace_settings", [], |row| row.get(0))
}

/// That a Member's Tokens and connected apps are stopped, because they have
/// not signed in through the Identity Provider for as long as the Workspace
/// allows. Nothing is revoked: they work again once the Member signs in
/// through the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppedTokens {
    /// When they stopped, in seconds since the Unix epoch.
    pub since: i64,
    provider: String,
    days: u32,
}

impl StoppedTokens {
    /// What whoever uses one of the Tokens is told: why it is refused and
    /// what brings it back.
    pub fn message(&self) -> String {
        let StoppedTokens { provider, days, .. } = self;
        let unit = if *days == 1 { "day" } else { "days" };
        format!(
            "This Token is stopped, because the Member it acts for last signed in to Turtle with {provider} more than {days} {unit} ago. It works again as soon as they sign in to Turtle with {provider}."
        )
    }
}

/// Whether the Tokens of an account are stopped for want of a recent
/// sign-in through the provider: the one place that decides it, for a Token
/// made by hand and a connected app alike. It holds only for a Member linked
/// to the Identity Provider that is set up: not for a Guest, whom the
/// organisation's provider usually does not know, not for a Member who
/// never signed in through it, and not for a standalone Agent, which is no
/// account.
pub(super) fn stopped_tokens(core: &Core, db: &Connection, member_id: &str, now: i64) -> rusqlite::Result<Option<StoppedTokens>> {
    let Some(provider) = core.identity_provider() else { return Ok(None) };
    let Some(days) = tokens_need_sign_in_days(core, db)? else { return Ok(None) };
    let last_sign_in: Option<i64> = db.query_row(
        "SELECT MAX(provider_links.last_sign_in_at)
         FROM provider_links JOIN members ON members.id = provider_links.member_id
         WHERE provider_links.member_id = ?1 AND provider_links.issuer = ?2 AND NOT members.guest",
        [member_id, provider.issuer.as_str()],
        |row| row.get(0),
    )?;
    let Some(last_sign_in) = last_sign_in else { return Ok(None) };
    let since = last_sign_in + i64::from(days) * SECONDS_PER_DAY;
    Ok((since <= now).then(|| StoppedTokens { since, provider: provider.name.clone(), days }))
}

/// What whoever runs Turtle is told at start when Tokens need a recent
/// sign-in but no Identity Provider is set up, so they know why nobody's
/// Tokens stop.
pub fn tokens_need_sign_in_notice(core: &Core) -> Result<Option<&'static str>, OpError> {
    if core.identity_provider().is_some() || stored_tokens_need_sign_in_days(&core.db())?.is_none() {
        return Ok(None);
    }
    Ok(Some(
        "Tokens are set to stop without a recent sign-in through the Identity Provider, but none is set up: no Token stops for that until one is.",
    ))
}

fn allowed_email_domains(db: &Connection) -> Result<Vec<String>, OpError> {
    let stored: String = db.query_row("SELECT allowed_email_domains FROM workspace_settings", [], |row| row.get(0))?;
    Ok(serde_json::from_str(&stored).map_err(|error| anyhow::anyhow!("the allowed email domains are unreadable: {error}"))?)
}

fn require_workspace_admin(principal: &Principal) -> Result<(), OpError> {
    super::require_workspace_admin(principal, "Only a Workspace Admin can change how people sign in.")
}

/// Whether the caller acts through a session that was started through the
/// provider. A Token is no session.
fn signed_in_through_provider(db: &Connection, principal: &Principal) -> rusqlite::Result<bool> {
    let Principal::Member { session: Some(session), token: None, .. } = principal else { return Ok(false) };
    Ok(db
        .query_row("SELECT through_provider FROM sessions WHERE id = ?1", [&session.0], |row| row.get(0))
        .optional()?
        .unwrap_or(false))
}

fn settings(core: &Core, db: &Connection, principal: &Principal) -> Result<SignInSettings, OpError> {
    Ok(SignInSettings {
        identity_provider: core.identity_provider().map(|provider| provider.name.clone()),
        allowed_email_domains: allowed_email_domains(db)?,
        member_password_sign_in: member_password_sign_in(core, db)?,
        signed_in_through_provider: signed_in_through_provider(db, principal)?,
        tokens_need_sign_in_days: tokens_need_sign_in_days(core, db)?,
    })
}

pub fn get_sign_in_settings(core: &Core, principal: &Principal, _: Nothing) -> OpResult<SignInSettings> {
    require_workspace_admin(principal)?;
    Ok(settings(core, &core.db(), principal)?.into())
}

pub fn set_allowed_email_domains(core: &Core, principal: &Principal, input: AllowedEmailDomains) -> OpResult<SignInSettings> {
    require_workspace_admin(principal)?;
    let mut domains = input.domains.iter().map(|domain| valid_domain(domain)).collect::<Result<Vec<_>, _>>()?;
    domains.sort();
    domains.dedup();
    let db = core.db();
    let stored = serde_json::to_string(&domains).map_err(|error| anyhow::anyhow!("writing the domains failed: {error}"))?;
    db.execute("UPDATE workspace_settings SET allowed_email_domains = ?1", [stored])?;
    Ok(settings(core, &db, principal)?.into())
}

pub fn set_member_password_sign_in(core: &Core, principal: &Principal, input: PasswordSignInSwitch) -> OpResult<SignInSettings> {
    require_workspace_admin(principal)?;
    let db = core.db();
    if !input.on {
        let Some(provider) = core.identity_provider() else {
            return Err(OpError::Conflict(
                "No Identity Provider is set up, so Members can only sign in with a password.".into(),
            ));
        };
        // Signing in through the provider shows that it works, so nobody is
        // locked out by a provider that was set up wrong.
        if !signed_in_through_provider(&db, principal)? {
            let provider = &provider.name;
            return Err(OpError::NotPermitted(format!(
                "Sign in with {provider} first, to show that it works. Then turn off password sign-in for Members."
            )));
        }
    }
    db.execute("UPDATE workspace_settings SET member_password_sign_in = ?1", [input.on])?;
    Ok(settings(core, &db, principal)?.into())
}

pub fn set_tokens_need_sign_in(core: &Core, principal: &Principal, input: TokensNeedSignIn) -> OpResult<SignInSettings> {
    require_workspace_admin(principal)?;
    if let Some(days) = input.days {
        if core.identity_provider().is_none() {
            return Err(OpError::Conflict(
                "No Identity Provider is set up, so nobody can sign in through one to keep their Tokens working.".into(),
            ));
        }
        if !(1..=MAX_DAYS_WITHOUT_SIGN_IN).contains(&days) {
            return Err(OpError::InvalidInput(format!("Enter a number of days from 1 to {MAX_DAYS_WITHOUT_SIGN_IN}.")));
        }
    }
    let db = core.db();
    db.execute("UPDATE workspace_settings SET tokens_need_sign_in_days = ?1", [input.days])?;
    let settings = settings(core, &db, principal)?;
    drop(db);
    // Open editors of Agents recheck whether their Token may go on.
    core.access_changed();
    Ok(settings.into())
}

/// An email domain as it is stored: lowercase, without `@` or a final dot.
fn valid_domain(written: &str) -> Result<String, OpError> {
    let domain = written.trim().trim_start_matches('@').trim_end_matches('.').to_lowercase();
    let well_formed = domain.contains('.')
        && domain.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                // Providers send addresses in ASCII, internationalised domains as xn--.
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    // Quoted as Rust writes a string, so what cannot be seen shows.
    let written = format!("{:?}", written.trim());
    if !domain.is_ascii() {
        return Err(OpError::InvalidInput(format!("Enter {written} in the form that begins with xn--, as providers send it.")));
    }
    if !well_formed {
        return Err(OpError::InvalidInput(format!("Enter email domains such as example.org, not {written}.")));
    }
    Ok(domain)
}

/// Who the provider says someone is, read from an ID token Turtle accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderIdentity {
    pub issuer: String,
    /// The provider's identifier for the person, which never changes.
    pub subject: String,
    pub email: Option<String>,
    /// What the provider says about the address: `None` when it says nothing.
    pub email_verified: Option<bool>,
    pub name: Option<String>,
    /// What the groups claim lists: `None` when the settings name no such
    /// claim or the token does not hold it, which is not the same as an
    /// empty list. Entra ID leaves the claim out for someone in very many
    /// groups, and taking that for "in no group" would take access away.
    pub groups: Option<Vec<String>>,
}

/// Why someone the provider vouched for does not get in. Each says what to
/// do next on the sign-in screen.
#[derive(Debug)]
pub enum Refusal {
    /// No account, invitation or allowed domain fits.
    NoAccount,
    /// The provider did not vouch for the address, and no account is linked.
    UnverifiedEmail,
    /// The account is deactivated.
    Deactivated,
    /// The address belongs to an account already linked to someone else at
    /// this provider.
    AddressTaken,
    Failed(OpError),
}

impl<E: Into<OpError>> From<E> for Refusal {
    fn from(error: E) -> Self {
        Refusal::Failed(error.into())
    }
}

/// Someone signed in through the provider, with the secret of their new session.
#[derive(Debug)]
pub struct Admitted {
    pub session_secret: String,
}

/// Decides who someone the provider vouched for is in Turtle, and signs
/// them in. Checked in this order:
///
/// 1. the account already linked to the provider's issuer and subject;
/// 2. the account with the same email address, not yet linked: it is linked;
/// 3. an open invitation for that address, as a Member or as a Guest;
/// 4. an allowed email domain: a new Member;
/// 5. otherwise nobody.
///
/// Steps 2 to 4 trust the address only when the provider vouches for it,
/// so nobody takes over an account by claiming its address at the provider.
///
/// When the settings name a groups claim, the Groups tied to the provider
/// are then brought in line with it, in the same transaction.
pub fn admit(core: &Core, identity: ProviderIdentity) -> Result<Admitted, Refusal> {
    let trusted = trusted_email(core, &identity);
    let now = core.now();
    let mut db = core.db();
    let transaction = db.transaction()?;

    let linked: Option<(String, bool)> = transaction
        .query_row(
            "SELECT members.id, members.deactivated_at IS NOT NULL
             FROM provider_links JOIN members ON members.id = provider_links.member_id
             WHERE provider_links.issuer = ?1 AND provider_links.subject = ?2",
            [&identity.issuer, &identity.subject],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let member_id = match linked {
        Some((_, true)) => return Err(Refusal::Deactivated),
        Some((id, false)) => {
            // What `stopped_tokens` counts from: their Tokens work again.
            transaction.execute(
                "UPDATE provider_links SET last_sign_in_at = ?1 WHERE issuer = ?2 AND subject = ?3",
                rusqlite::params![now, identity.issuer, identity.subject],
            )?;
            // The account follows the person, not the address: a new address
            // the provider vouches for is taken, unless another account has it.
            if let Some(email) = &trusted {
                transaction.execute(
                    "UPDATE members SET email = ?1
                     WHERE id = ?2 AND NOT EXISTS (SELECT 1 FROM members WHERE email = ?1)",
                    [email, &id],
                )?;
            }
            id
        }
        None => {
            let Some(email) = trusted else { return Err(Refusal::UnverifiedEmail) };
            let id = match existing_account(&transaction, &identity.issuer, &email)? {
                Some(id) => id,
                None => new_account(core, &transaction, &identity, &email, now)?,
            };
            transaction.execute(
                "INSERT INTO provider_links (issuer, subject, member_id, linked_at, last_sign_in_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                rusqlite::params![identity.issuer, identity.subject, id, now],
            )?;
            id
        }
    };
    let groups_changed = follow_provider_groups(core, &transaction, &member_id, identity.groups.as_deref())?;
    let session_secret = start_provider_session(core, &transaction, &member_id)?;
    transaction.commit()?;
    if groups_changed {
        core.access_changed();
    }
    Ok(Admitted { session_secret })
}

/// Puts someone who signed in through the provider into the Groups tied to
/// what its groups claim lists and takes them out of the other tied ones.
/// A token without the claim changes nothing. Returns whether anything
/// changed.
fn follow_provider_groups(core: &Core, db: &Connection, member_id: &str, groups: Option<&[String]>) -> Result<bool, OpError> {
    let Some(claim) = core.identity_provider().and_then(|provider| provider.groups_claim.as_deref()) else { return Ok(false) };
    let Some(groups) = groups else {
        eprintln!("the ID token of account {member_id} holds no {claim} claim, so the Groups they are in stay as they were");
        return Ok(false);
    };
    Ok(super::groups::follow_provider(db, member_id, groups)?)
}

/// The address in the ID token, if the provider vouches for it: it says
/// `email_verified: true`, or says nothing and the settings trust that.
fn trusted_email(core: &Core, identity: &ProviderIdentity) -> Option<String> {
    let trust_silence = core.identity_provider().is_some_and(|provider| provider.trust_email_without_verified);
    let vouched = match identity.email_verified {
        Some(verified) => verified,
        None => trust_silence,
    };
    let email = identity.email.as_deref().filter(|_| vouched)?;
    valid_email(email).ok()
}

/// The account with this address, to be linked: none if there is none, and
/// a refusal if it is deactivated or already linked to someone else here.
fn existing_account(db: &Connection, issuer: &str, email: &str) -> Result<Option<String>, Refusal> {
    let found: Option<(String, bool, bool)> = db
        .query_row(
            "SELECT id, deactivated_at IS NOT NULL,
                    EXISTS (SELECT 1 FROM provider_links WHERE member_id = members.id AND issuer = ?2)
             FROM members WHERE email = ?1",
            [email, issuer],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    match found {
        None => Ok(None),
        Some((_, true, _)) => Err(Refusal::Deactivated),
        Some((_, false, true)) => Err(Refusal::AddressTaken),
        Some((id, false, false)) => Ok(Some(id)),
    }
}

/// Creates the account of someone with an open invitation or an address in
/// an allowed domain, without a password; refuses anyone else.
fn new_account(core: &Core, db: &Connection, identity: &ProviderIdentity, email: &str, now: i64) -> Result<String, Refusal> {
    let invited_as_member: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM single_use_links WHERE kind = 'invitation' AND email = ?1 AND expires_at > ?2)",
        rusqlite::params![email, now],
        |row| row.get(0),
    )?;
    let guest = if invited_as_member {
        false
    } else if super::guests::any_usable_for(db, email, now)? {
        true
    } else if allowed_email_domains(db)?.iter().any(|allowed| domain_of(email) == allowed) {
        false
    } else {
        return Err(Refusal::NoAccount);
    };
    let id = random_hex(16)?;
    let name = identity
        .name
        .as_deref()
        .and_then(|name| valid_name(name).ok())
        .unwrap_or_else(|| email.split('@').next().unwrap_or(email).to_string());
    db.execute(
        "INSERT INTO members (id, email, name, password_hash, workspace_admin, guest, created_at)
         VALUES (?1, ?2, ?3, '', 0, ?4, ?5)",
        rusqlite::params![id, email, name, guest, now],
    )?;
    db.execute("DELETE FROM single_use_links WHERE kind = 'invitation' AND email = ?1", [email])?;
    if !guest {
        super::areas::create_personal_area(db, &id, now)?;
    }
    // A Guest gets the Grants of every invitation to their address; so does
    // a Member, as when they accept an invitation.
    super::guests::grant_the_others(db, email, &id, now)?;
    core.access_changed();
    Ok(id)
}

fn domain_of(email: &str) -> &str {
    email.rsplit_once('@').map_or("", |(_, domain)| domain)
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::accounts::{
        create_first_account, get_session, principal_for_session, sign_in, Credentials, NewAccount, PROVIDER_SESSION_LIFETIME,
    };
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::guests::{invite_guest, GuestInvite};
    use crate::ops::members::{
        create_password_reset, deactivate_member, invite_member, list_members, request_password_reset, Invite, MemberEntry, MemberId,
        ResetRequest,
    };
    use crate::ops::permissions::Role;
    use crate::ops::testing::{fresh, fresh_with_mail, guest, member, TestCore};
    use crate::ops::SessionChange;

    const ISSUER: &str = "https://id.example.org";

    fn provider(trust_email_without_verified: bool) -> ProviderSettings {
        ProviderSettings { name: "Example ID".into(), issuer: ISSUER.into(), trust_email_without_verified, groups_claim: None }
    }

    fn with_provider() -> TestCore {
        let mut core = fresh();
        core.core.set_identity_provider(Some(provider(false)));
        core
    }

    fn person(subject: &str, email: &str) -> ProviderIdentity {
        ProviderIdentity {
            issuer: ISSUER.into(),
            subject: subject.into(),
            email: Some(email.into()),
            email_verified: Some(true),
            name: Some("Grace Hopper".into()),
            groups: None,
        }
    }

    /// Ada, the first account and Workspace Admin, signed in with her password.
    fn ada(core: &Core) -> Principal {
        let created = create_first_account(
            core,
            &Principal::Anonymous,
            NewAccount { name: "Ada".into(), email: "ada@example.org".into(), password: "correct horse battery".into() },
        )
        .unwrap();
        let SessionChange::Start(secret) = created.session else { panic!("no session") };
        principal_for_session(core, &secret).unwrap()
    }

    fn signed_in(core: &Core, admitted: Admitted) -> Principal {
        let principal = principal_for_session(core, &admitted.session_secret).unwrap();
        assert_ne!(principal, Principal::Anonymous, "the session works");
        principal
    }

    /// Who someone signed in is, as `get_session` says.
    fn who(core: &Core, principal: &Principal) -> crate::ops::accounts::Member {
        get_session(core, principal, Nothing {}).unwrap().output.member.expect("someone is signed in")
    }

    fn entries(core: &Core, admin: &Principal) -> Vec<MemberEntry> {
        list_members(core, admin, Nothing {}).unwrap().output.members
    }

    fn admitted(core: &Core, identity: ProviderIdentity) -> Principal {
        signed_in(core, admit(core, identity).unwrap())
    }

    fn allow(core: &Core, admin: &Principal, domains: &[&str]) {
        let domains = domains.iter().map(|domain| domain.to_string()).collect();
        set_allowed_email_domains(core, admin, AllowedEmailDomains { domains }).unwrap();
    }

    #[test]
    fn an_existing_member_is_linked_by_a_verified_address_and_then_found_by_subject_after_it_changed() {
        let core = with_provider();
        let admin = ada(&core);
        let grace = member(&core, "Grace", false);

        let first = admitted(&core, person("subject-grace", "member-grace@example.org"));
        assert_eq!(who(&core, &first).id, "member-grace");

        // The provider now knows her by another address.
        let later = admitted(&core, person("subject-grace", "grace.hopper@example.org"));
        assert_eq!(who(&core, &later).id, "member-grace");
        assert_eq!(who(&core, &grace).email, "grace.hopper@example.org", "the new address is taken");
        assert_eq!(entries(&core, &admin).len(), 2, "nobody new");
    }

    #[test]
    fn a_new_address_another_account_has_is_not_taken() {
        let core = with_provider();
        ada(&core);
        member(&core, "Grace", false);
        admitted(&core, person("subject-grace", "member-grace@example.org"));

        let later = admitted(&core, person("subject-grace", "ada@example.org"));
        assert_eq!(who(&core, &later).email, "member-grace@example.org");
    }

    #[test]
    fn an_existing_guest_is_linked_and_stays_a_guest() {
        let core = with_provider();
        ada(&core);
        guest(&core, "Gus");

        let gus = admitted(&core, person("subject-gus", "guest-gus@example.org"));
        let found = who(&core, &gus);
        assert_eq!(found.id, "guest-gus");
        assert!(found.guest);
    }

    #[test]
    fn an_open_member_invitation_is_accepted_with_the_name_from_the_provider_and_no_password() {
        let core = with_provider();
        let admin = ada(&core);
        invite_member(&core, &admin, Invite { email: "grace@example.org".into() }).unwrap();

        let grace = admitted(&core, person("subject-grace", "Grace@Example.org"));
        let found = who(&core, &grace);
        assert_eq!((found.name.as_str(), found.email.as_str(), found.guest), ("Grace Hopper", "grace@example.org", false));
        let areas = crate::ops::areas::list_areas(&core, &grace, Nothing {}).unwrap().output.areas;
        assert!(areas.first().is_some_and(|area| area.personal), "a new Member has a Personal Area");

        // No password matches an account made through the provider.
        let password = Credentials { email: "grace@example.org".into(), password: "".into() };
        assert_eq!(sign_in(&core, &Principal::Anonymous, None, password).unwrap_err().kind(), "not_permitted");
        // The invitation is used up: a second person with that address is not let in by it.
        assert!(matches!(admit(&core, person("subject-other", "grace@example.org")), Err(Refusal::AddressTaken)));
    }

    #[test]
    fn an_open_guest_invitation_is_accepted_with_its_grant() {
        let core = with_provider();
        let admin = ada(&core);
        let area = create_area(&core, &admin, NewArea { name: "Handbook".into() }).unwrap().output.id;
        let invite = GuestInvite { area_id: area.clone(), entry_id: None, email: "gus@partner.example".into(), role: Role::Read };
        invite_guest(&core, &admin, invite).unwrap();

        let gus = admitted(&core, person("subject-gus", "gus@partner.example"));
        assert!(who(&core, &gus).guest);
        let areas = crate::ops::areas::list_areas(&core, &gus, Nothing {}).unwrap().output.areas;
        assert_eq!(areas.iter().map(|area| area.id.as_str()).collect::<Vec<_>>(), [area.as_str()]);
    }

    #[test]
    fn someone_from_an_allowed_domain_becomes_a_member() {
        let core = with_provider();
        let admin = ada(&core);
        allow(&core, &admin, &["example.org"]);

        let grace = admitted(&core, person("subject-grace", "grace@example.org"));
        let found = who(&core, &grace);
        assert_eq!((found.name.as_str(), found.guest, found.workspace_admin), ("Grace Hopper", false, false));
        assert!(matches!(admit(&core, person("subject-mallory", "mallory@evil.example")), Err(Refusal::NoAccount)));
        // Only that domain, not one beneath or around it.
        assert!(matches!(admit(&core, person("subject-sub", "x@sub.example.org")), Err(Refusal::NoAccount)));
    }

    #[test]
    fn everyone_else_is_refused_and_nothing_is_created() {
        let core = with_provider();
        let admin = ada(&core);
        assert!(matches!(admit(&core, person("subject-eve", "eve@example.org")), Err(Refusal::NoAccount)));
        assert_eq!(entries(&core, &admin).len(), 1);
    }

    #[test]
    fn an_address_that_is_not_one_creates_nobody_though_it_ends_in_an_allowed_domain() {
        let core = with_provider();
        let admin = ada(&core);
        allow(&core, &admin, &["example.org"]);
        for email in ["evil@elsewhere.test@example.org", "@example.org", "no one@example.org"] {
            assert!(matches!(admit(&core, person("subject-x", email)), Err(Refusal::UnverifiedEmail)), "{email}");
        }
        assert_eq!(entries(&core, &admin).len(), 1, "nobody was created");
    }

    #[test]
    fn an_address_the_provider_does_not_vouch_for_links_nothing_and_creates_nothing() {
        let core = with_provider();
        let admin = ada(&core);
        member(&core, "Grace", false);
        allow(&core, &admin, &["example.org"]);
        invite_member(&core, &admin, Invite { email: "new@example.org".into() }).unwrap();
        for (email, verified) in [
            ("member-grace@example.org", Some(false)),
            ("member-grace@example.org", None),
            ("ada@example.org", None),
            ("new@example.org", Some(false)),
            ("someone@example.org", None),
        ] {
            let identity = ProviderIdentity { email_verified: verified, ..person("subject-x", email) };
            assert!(matches!(admit(&core, identity), Err(Refusal::UnverifiedEmail)), "{email} {verified:?}");
        }
        assert_eq!(entries(&core, &admin).len(), 2, "nobody was created");
        let links: i64 = core.db().query_row("SELECT count(*) FROM provider_links", [], |row| row.get(0)).unwrap();
        assert_eq!(links, 0, "nobody was linked");
    }

    #[test]
    fn with_the_setting_an_address_without_email_verified_is_trusted_but_never_one_called_unverified() {
        let mut core = fresh();
        core.core.set_identity_provider(Some(provider(true)));
        ada(&core);
        member(&core, "Grace", false);

        let silent = ProviderIdentity { email_verified: None, ..person("subject-grace", "member-grace@example.org") };
        assert_eq!(who(&core, &admitted(&core, silent)).id, "member-grace");
        let unverified = ProviderIdentity { email_verified: Some(false), ..person("subject-ada", "ada@example.org") };
        assert!(matches!(admit(&core, unverified), Err(Refusal::UnverifiedEmail)));
    }

    #[test]
    fn a_deactivated_account_is_refused_linked_or_not() {
        let core = with_provider();
        let admin = ada(&core);
        member(&core, "Grace", false);
        member(&core, "Ken", false);
        admitted(&core, person("subject-grace", "member-grace@example.org"));
        for id in ["member-grace", "member-ken"] {
            deactivate_member(&core, &admin, MemberId { id: id.into() }).unwrap();
        }

        assert!(matches!(admit(&core, person("subject-grace", "member-grace@example.org")), Err(Refusal::Deactivated)));
        assert!(matches!(admit(&core, person("subject-ken", "member-ken@example.org")), Err(Refusal::Deactivated)));
    }

    #[test]
    fn a_session_started_through_the_provider_ends_after_seven_days() {
        let core = with_provider();
        ada(&core);
        member(&core, "Grace", false);
        let admitted = admit(&core, person("subject-grace", "member-grace@example.org")).unwrap();
        let secret = admitted.session_secret.clone();
        signed_in(&core, admitted);

        core.advance(PROVIDER_SESSION_LIFETIME - 1);
        assert_ne!(principal_for_session(&core, &secret).unwrap(), Principal::Anonymous);
        core.advance(1);
        assert_eq!(principal_for_session(&core, &secret).unwrap(), Principal::Anonymous);
    }

    fn password(email: &str) -> Credentials {
        Credentials { email: email.into(), password: "correct horse battery".into() }
    }

    /// Gives a test account the password `correct horse battery`.
    fn set_password(core: &Core, id: &str) {
        let hash = crate::ops::accounts::hash_password("correct horse battery").unwrap();
        core.db().execute("UPDATE members SET password_hash = ?1 WHERE id = ?2", [&hash, id]).unwrap();
    }

    #[test]
    fn only_a_workspace_admin_signed_in_through_the_provider_turns_password_sign_in_for_members_off() {
        let core = with_provider();
        let with_password = ada(&core);
        let off = || PasswordSignInSwitch { on: false };

        let refused = set_member_password_sign_in(&core, &with_password, off()).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        assert_eq!(refused.message(), "Sign in with Example ID first, to show that it works. Then turn off password sign-in for Members.");
        let grace = member(&core, "Grace", false);
        assert_eq!(set_member_password_sign_in(&core, &grace, off()).unwrap_err().kind(), "not_permitted");

        let through_provider = admitted(&core, person("subject-ada", "ada@example.org"));
        let settings = set_member_password_sign_in(&core, &through_provider, off()).unwrap().output;
        assert!(!settings.member_password_sign_in);
        assert!(settings.signed_in_through_provider);
        // Turning it on again needs no proof.
        assert!(set_member_password_sign_in(&core, &with_password, PasswordSignInSwitch { on: true }).unwrap().output.member_password_sign_in);
    }

    /// A Workspace with Password sign-in for Members turned off by Ada,
    /// signed in through the provider, and Grace, a Member, and Gus, a
    /// Guest, who both have the password `correct horse battery`.
    fn passwords_off() -> TestCore {
        let core = with_provider();
        ada(&core);
        member(&core, "Grace", false);
        guest(&core, "Gus");
        set_password(&core, "member-grace");
        set_password(&core, "guest-gus");
        let admin = admitted(&core, person("subject-ada", "ada@example.org"));
        set_member_password_sign_in(&core, &admin, PasswordSignInSwitch { on: false }).unwrap();
        core
    }

    #[test]
    fn with_password_sign_in_for_members_off_a_members_password_is_refused_like_a_wrong_one_and_a_guests_works() {
        let core = passwords_off();

        let member = sign_in(&core, &Principal::Anonymous, None, password("member-grace@example.org")).unwrap_err();
        let wrong = sign_in(&core, &Principal::Anonymous, None, Credentials { password: "wrong".into(), ..password("guest-gus@example.org") })
            .unwrap_err();
        assert_eq!((member.kind(), member.message()), (wrong.kind(), wrong.message()));
        assert!(sign_in(&core, &Principal::Anonymous, None, password("guest-gus@example.org")).is_ok());

        let offered = get_session(&core, &Principal::Anonymous, Nothing {}).unwrap().output.identity_provider;
        assert_eq!(
            offered,
            Some(OfferedProvider { name: "Example ID".into(), start_address: "/oidc/start".into(), member_password_sign_in: false })
        );
    }

    #[test]
    fn with_password_sign_in_for_members_off_password_resets_do_nothing_for_members() {
        let (core, mailer) = fresh_with_mail(crate::mail::fake::FakeMailer::default());
        let mut core = core;
        core.core.set_identity_provider(Some(provider(false)));
        ada(&core);
        member(&core, "Grace", false);
        guest(&core, "Gus");
        let admin = admitted(&core, person("subject-ada", "ada@example.org"));
        set_member_password_sign_in(&core, &admin, PasswordSignInSwitch { on: false }).unwrap();

        let before = mailer.sent().len();
        request_password_reset(&core, &Principal::Anonymous, ResetRequest { email: "member-grace@example.org".into() }).unwrap();
        request_password_reset(&core, &Principal::Anonymous, ResetRequest { email: "guest-gus@example.org".into() }).unwrap();
        // The mail goes out in the background.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while mailer.sent().len() < before + 1 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        let sent: Vec<String> = mailer.sent()[before..].iter().map(|mail| mail.to.clone()).collect();
        assert_eq!(sent, ["guest-gus@example.org"]);

        let refused = create_password_reset(&core, &admin, MemberId { id: "member-grace".into() }).unwrap_err();
        assert_eq!(refused.message(), "Members sign in with Example ID here, not with a password.");
        assert!(create_password_reset(&core, &admin, MemberId { id: "guest-gus".into() }).is_ok());
    }

    #[test]
    fn without_a_provider_passwords_work_for_everyone_whatever_was_switched() {
        let mut core = passwords_off();
        core.core.set_identity_provider(None);

        assert!(sign_in(&core, &Principal::Anonymous, None, password("member-grace@example.org")).is_ok());
        assert_eq!(get_session(&core, &Principal::Anonymous, Nothing {}).unwrap().output.identity_provider, None);
        assert!(password_sign_in_notice(&core).unwrap().is_some(), "whoever runs Turtle is told");
    }

    #[test]
    fn with_password_sign_in_for_members_on_nobody_is_told_anything_at_start() {
        assert_eq!(password_sign_in_notice(&fresh()).unwrap(), None);
    }

    #[test]
    fn a_demo_offers_no_provider() {
        let mut core = with_provider();
        let demo = crate::demo::from_settings(Some("demo@example.org"), Some("try turtle now"), None).unwrap();
        core.core.set_demo(demo);
        assert_eq!(get_session(&core, &Principal::Anonymous, Nothing {}).unwrap().output.identity_provider, None);
    }

    #[test]
    fn the_sign_in_screen_learns_the_providers_name_and_nothing_else_about_it() {
        let core = with_provider();
        let session = serde_json::to_value(get_session(&core, &Principal::Anonymous, Nothing {}).unwrap().output).unwrap();
        assert_eq!(
            session["identity_provider"],
            serde_json::json!({ "name": "Example ID", "start_address": "/oidc/start", "member_password_sign_in": true })
        );
        assert!(!session.to_string().contains(ISSUER));
    }

    #[test]
    fn allowed_email_domains_are_stored_lowercase_once_each_and_must_be_domains() {
        let core = with_provider();
        let admin = ada(&core);
        allow(&core, &admin, &[" Example.ORG ", "@partner.example", "example.org.", "xn--bcher-kva.example"]);
        let settings = get_sign_in_settings(&core, &admin, Nothing {}).unwrap().output;
        assert_eq!(settings.allowed_email_domains, ["example.org", "partner.example", "xn--bcher-kva.example"]);
        assert_eq!(settings.identity_provider.as_deref(), Some("Example ID"));

        for invalid in ["localhost", "ada@example.org", "exa mple.org", "-bad.example", "", "bücher.example"] {
            let input = AllowedEmailDomains { domains: vec![invalid.into()] };
            assert_eq!(set_allowed_email_domains(&core, &admin, input).unwrap_err().kind(), "invalid_input", "{invalid}");
        }
        let grace = member(&core, "Grace", false);
        let input = AllowedEmailDomains { domains: vec!["example.org".into()] };
        assert_eq!(set_allowed_email_domains(&core, &grace, input).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn an_address_linked_to_someone_else_at_the_provider_is_not_linked_again() {
        let core = with_provider();
        ada(&core);
        member(&core, "Grace", false);
        admitted(&core, person("subject-grace", "member-grace@example.org"));
        // Grace's link moves on with her; someone else claiming her address
        // later is not let into her account.
        assert!(matches!(admit(&core, person("subject-impostor", "member-grace@example.org")), Err(Refusal::AddressTaken)));
    }

    #[test]
    fn with_password_sign_in_for_members_off_a_member_invitation_is_not_accepted_with_a_password() {
        let core = passwords_off();
        let admin = admitted(&core, person("subject-ada", "ada@example.org"));
        let link = invite_member(&core, &admin, Invite { email: "new@example.org".into() }).unwrap().output;
        let secret = link.address.unwrap().rsplit('/').next().unwrap().to_string();
        let joining = crate::ops::members::Joining { secret, name: "New".into(), password: "correct horse battery".into() };
        let refused = crate::ops::members::accept_invitation(&core, &Principal::Anonymous, None, joining).unwrap_err();
        assert_eq!(refused.message(), "Members sign in with Example ID here, not with a password.");
    }

    mod groups_from_the_provider {
        use super::*;
        use crate::ops::grants::{set_grant, GrantHolder, SetGrant};
        use crate::ops::groups::{
            add_group_member, create_group, get_group, list_groups, remove_group_member, tie_group, Group, GroupId, GroupMembership,
            NewGroup, TieGroup,
        };

        /// Whether `who` sees the Area.
        fn reaches(core: &Core, who: &Principal, area_id: &str) -> bool {
            crate::ops::areas::list_areas(core, who, Nothing {}).unwrap().output.areas.iter().any(|area| area.id == area_id)
        }

        /// A Workspace whose provider lists people's groups in `groups`,
        /// with Ada, its Workspace Admin, and Grace, a Member.
        fn workspace() -> (TestCore, Principal) {
            let mut core = fresh();
            core.core.set_identity_provider(Some(ProviderSettings { groups_claim: Some("groups".into()), ..provider(false) }));
            let admin = ada(&core);
            member(&core, "Grace", false);
            (core, admin)
        }

        fn in_groups(subject: &str, email: &str, groups: Option<&[&str]>) -> ProviderIdentity {
            ProviderIdentity { groups: groups.map(|groups| groups.iter().map(|group| group.to_string()).collect()), ..person(subject, email) }
        }

        fn grace_in(groups: Option<&[&str]>) -> ProviderIdentity {
            in_groups("subject-grace", "member-grace@example.org", groups)
        }

        fn group_called(core: &Core, admin: &Principal, name: &str, tied_to: Option<&str>) -> Group {
            let group = create_group(core, admin, NewGroup { name: name.into() }).unwrap().output;
            match tied_to {
                Some(value) => tie(core, admin, &group, Some(value)).unwrap(),
                None => group,
            }
        }

        fn tie(core: &Core, admin: &Principal, group: &Group, value: Option<&str>) -> Result<Group, OpError> {
            tie_group(core, admin, TieGroup { id: group.id.clone(), provider_group: value.map(String::from) }).map(|reply| reply.output)
        }

        /// The names of the Members in a Group.
        fn members(core: &Core, admin: &Principal, group: &Group) -> Vec<String> {
            let group = get_group(core, admin, GroupId { id: group.id.clone() }).unwrap().output;
            group.members.into_iter().map(|member| member.name).collect()
        }

        fn membership(group: &Group, member_id: &str) -> GroupMembership {
            GroupMembership { group_id: group.id.clone(), member_id: member_id.into() }
        }

        #[test]
        fn signing_in_puts_a_member_into_the_tied_groups_the_claim_lists_and_takes_them_out_of_the_others_with_their_access() {
            let (core, admin) = workspace();
            let platform = group_called(&core, &admin, "Platform", Some("platform-team"));
            let design = group_called(&core, &admin, "Design", Some("design-team"));
            let area = create_area(&core, &admin, NewArea { name: "Engineering".into() }).unwrap().output.id;
            let grant = SetGrant { area_id: area.clone(), entry_id: None, holder: GrantHolder::Group { group_id: platform.id.clone() }, role: Role::Write };
            set_grant(&core, &admin, grant).unwrap();
            let mut watching = core.watch_access();

            let grace = admitted(&core, grace_in(Some(&["platform-team", "unknown-team"])));

            assert_eq!(members(&core, &admin, &platform), ["Grace"]);
            assert!(members(&core, &admin, &design).is_empty());
            assert!(reaches(&core, &grace, &area));
            assert!(watching.has_changed().unwrap(), "open editors check their access again");
            watching.mark_unchanged();

            admitted(&core, grace_in(Some(&["design-team"])));

            assert!(members(&core, &admin, &platform).is_empty());
            assert_eq!(members(&core, &admin, &design), ["Grace"]);
            assert!(!reaches(&core, &grace, &area));
            assert!(watching.has_changed().unwrap());
        }

        #[test]
        fn with_tokens_needing_a_recent_sign_in_a_token_never_acts_on_groups_older_than_the_set_time() {
            use crate::ops::tokens::{create_token, principal_for_token, NewToken};
            const DAY: i64 = 24 * 60 * 60;

            let (core, admin) = workspace();
            set_tokens_need_sign_in(&core, &admin, TokensNeedSignIn { days: Some(30) }).unwrap();
            let platform = group_called(&core, &admin, "Platform", Some("platform-team"));
            let area = create_area(&core, &admin, NewArea { name: "Engineering".into() }).unwrap().output.id;
            let grant = SetGrant { area_id: area.clone(), entry_id: None, holder: GrantHolder::Group { group_id: platform.id.clone() }, role: Role::Read };
            set_grant(&core, &admin, grant).unwrap();
            let grace = admitted(&core, grace_in(Some(&["platform-team"])));
            let input = NewToken { name: "Backup script".into(), read_only: false, area_ids: None, expires_at: None, agent_id: None };
            let value = create_token(&core, &grace, input).unwrap().output.value;
            // Whether the Token reaches the Area; nothing if it lets nobody act.
            let token_reaches = || principal_for_token(&core, &value).unwrap().map(|agent| reaches(&core, &agent, &area));

            core.advance(30 * DAY - 1);
            assert_eq!(token_reaches(), Some(true), "through the Group, as the provider said within the set time");
            core.advance(1);
            assert_eq!(token_reaches(), None, "what the provider said is too old to act on");

            // The provider has taken her out of its group meanwhile.
            admitted(&core, grace_in(Some(&[])));
            assert_eq!(token_reaches(), Some(false));
        }

        #[test]
        fn a_token_without_the_claim_changes_nothing_and_an_empty_claim_takes_a_member_out_of_every_tied_group() {
            let (core, admin) = workspace();
            let platform = group_called(&core, &admin, "Platform", Some("platform-team"));
            admitted(&core, grace_in(Some(&["platform-team"])));

            admitted(&core, grace_in(None));
            assert_eq!(members(&core, &admin, &platform), ["Grace"]);

            admitted(&core, grace_in(Some(&[])));
            assert!(members(&core, &admin, &platform).is_empty());
        }

        #[test]
        fn groups_that_are_not_tied_are_never_changed_by_signing_in() {
            let (core, admin) = workspace();
            let by_hand = group_called(&core, &admin, "Reviewers", None);
            let other = group_called(&core, &admin, "Writers", None);
            add_group_member(&core, &admin, membership(&by_hand, "member-grace")).unwrap();

            admitted(&core, grace_in(Some(&["Writers", "Reviewers"])));
            admitted(&core, grace_in(Some(&[])));

            assert_eq!(members(&core, &admin, &by_hand), ["Grace"]);
            assert!(members(&core, &admin, &other).is_empty());
        }

        #[test]
        fn values_are_compared_exactly() {
            let (core, admin) = workspace();
            let platform = group_called(&core, &admin, "Platform", Some("Platform-Team"));

            admitted(&core, grace_in(Some(&["platform-team", "Platform-Team "])));

            assert!(members(&core, &admin, &platform).is_empty());
        }

        #[test]
        fn a_guest_who_signs_in_with_a_matching_claim_is_in_no_group() {
            let (core, admin) = workspace();
            guest(&core, "Gus");
            let platform = group_called(&core, &admin, "Platform", Some("platform-team"));

            admitted(&core, in_groups("subject-gus", "guest-gus@example.org", Some(&["platform-team"])));

            assert!(members(&core, &admin, &platform).is_empty());
        }

        #[test]
        fn someone_new_from_an_allowed_domain_is_put_into_their_groups_at_once() {
            let (core, admin) = workspace();
            allow(&core, &admin, &["example.org"]);
            let platform = group_called(&core, &admin, "Platform", Some("platform-team"));

            admitted(&core, in_groups("subject-lin", "lin@example.org", Some(&["platform-team"])));

            assert_eq!(members(&core, &admin, &platform), ["Grace Hopper"]);
        }

        #[test]
        fn without_the_groups_claim_setting_no_group_can_be_tied_and_signing_in_changes_no_group() {
            let core = with_provider();
            let admin = ada(&core);
            member(&core, "Grace", false);
            let platform = group_called(&core, &admin, "Platform", None);
            add_group_member(&core, &admin, membership(&platform, "member-grace")).unwrap();

            let refused = tie(&core, &admin, &platform, Some("platform-team")).unwrap_err();
            assert_eq!(refused.kind(), "conflict");
            assert_eq!(list_groups(&core, &admin, Nothing {}).unwrap().output.identity_provider, None, "no screen offers tying");

            admitted(&core, grace_in(Some(&[])));
            assert_eq!(members(&core, &admin, &platform), ["Grace"]);
        }

        #[test]
        fn the_members_of_a_tied_group_are_not_changed_by_hand_until_it_is_untied_and_they_stay() {
            let (core, admin) = workspace();
            member(&core, "Ken", false);
            let platform = group_called(&core, &admin, "Platform", None);
            add_group_member(&core, &admin, membership(&platform, "member-ken")).unwrap();
            let tied = tie(&core, &admin, &platform, Some("platform-team")).unwrap();
            assert_eq!(tied.provider_group.as_deref(), Some("platform-team"));
            assert_eq!(tied.members.len(), 1, "who was in it stays until they next sign in");

            for refused in [
                add_group_member(&core, &admin, membership(&platform, "member-grace")).unwrap_err(),
                remove_group_member(&core, &admin, membership(&platform, "member-ken")).unwrap_err(),
            ] {
                assert_eq!(refused.kind(), "conflict");
                assert_eq!(
                    refused.message(),
                    "The Members of Platform come from the Identity Provider each time someone signs in through it. Untie the Group to change them by hand."
                );
            }
            admitted(&core, grace_in(Some(&["platform-team"])));

            let untied = tie(&core, &admin, &platform, None).unwrap();
            assert_eq!(untied.provider_group, None);
            assert_eq!(members(&core, &admin, &platform), ["Grace", "Ken"]);
            remove_group_member(&core, &admin, membership(&platform, "member-ken")).unwrap();
            admitted(&core, grace_in(Some(&[])));
            assert_eq!(members(&core, &admin, &platform), ["Grace"], "an untied Group no longer follows the provider");
        }

        #[test]
        fn a_second_group_cannot_be_tied_to_a_value_already_used() {
            let (core, admin) = workspace();
            group_called(&core, &admin, "Platform", Some("platform-team"));
            let design = group_called(&core, &admin, "Design", None);

            let refused = tie(&core, &admin, &design, Some(" platform-team ")).unwrap_err();
            assert_eq!(
                (refused.kind(), refused.message()),
                ("conflict", "Platform is already tied to platform-team. A group at the Identity Provider fills one Group only.")
            );
            // Another case is another value.
            assert_eq!(tie(&core, &admin, &design, Some("Platform-Team")).unwrap().provider_group.as_deref(), Some("Platform-Team"));
            assert_eq!(tie(&core, &admin, &design, Some("  ")).unwrap_err().kind(), "invalid_input");
        }

        #[test]
        fn only_a_workspace_admin_ties_a_group_and_only_they_are_told_it_can_be() {
            let (core, admin) = workspace();
            let platform = group_called(&core, &admin, "Platform", None);
            let ken = member(&core, "Ken", false);

            assert_eq!(tie(&core, &ken, &platform, Some("platform-team")).unwrap_err().kind(), "not_permitted");
            assert_eq!(tie(&core, &ken, &platform, None).unwrap_err().kind(), "not_permitted");
            assert_eq!(list_groups(&core, &admin, Nothing {}).unwrap().output.identity_provider.as_deref(), Some("Example ID"));
            assert_eq!(list_groups(&core, &ken, Nothing {}).unwrap().output.identity_provider, None);
        }

        #[test]
        fn a_tied_group_can_be_untied_after_the_groups_claim_setting_is_gone() {
            let (mut core, admin) = workspace();
            let platform = group_called(&core, &admin, "Platform", Some("platform-team"));
            core.core.set_identity_provider(Some(provider(false)));

            assert_eq!(tie(&core, &admin, &platform, None).unwrap().provider_group, None);
            add_group_member(&core, &admin, membership(&platform, "member-grace")).unwrap();
        }
    }

    mod tokens_need_a_recent_sign_in {
        use super::*;
        use crate::ops::agents::{create_agent, NewAgent};
        use crate::ops::connections::{
            answer_connection_request, exchange_code, refresh_connection, register_client, CodeExchange, ConnectionAnswer, GrantRefusal,
            IssuedAccess, NewClient, RefreshExchange,
        };
        use crate::ops::tokens::{
            create_token, list_members_tokens, list_tokens, principal_for_token, token_use, CreatedToken, NewToken, TokenUse, TokensOf,
        };

        const DAY: i64 = 24 * 60 * 60;
        const STOPPED: &str = "This Token is stopped, because the Member it acts for last signed in to Turtle with Example ID more than 30 days ago. It works again as soon as they sign in to Turtle with Example ID.";

        fn grace() -> ProviderIdentity {
            person("subject-grace", "member-grace@example.org")
        }

        fn need_sign_in(core: &Core, admin: &Principal, days: Option<u32>) -> SignInSettings {
            set_tokens_need_sign_in(core, admin, TokensNeedSignIn { days }).unwrap().output
        }

        /// A Workspace whose Tokens need a sign-in through the provider
        /// every 30 days, with Ada, its Workspace Admin.
        fn workspace() -> (TestCore, Principal) {
            let core = with_provider();
            let admin = ada(&core);
            need_sign_in(&core, &admin, Some(30));
            (core, admin)
        }

        fn token(core: &Core, owner: &Principal, name: &str) -> CreatedToken {
            let input = NewToken { name: name.into(), read_only: false, area_ids: None, expires_at: None, agent_id: None };
            create_token(core, owner, input).unwrap().output
        }

        fn works(core: &Core, token: &CreatedToken) -> bool {
            principal_for_token(core, &token.value).unwrap().is_some()
        }

        fn stopped_message(core: &Core, value: &str) -> Option<String> {
            match token_use(core, value).unwrap() {
                TokenUse::Stopped(stopped) => Some(stopped.message()),
                _ => None,
            }
        }

        #[test]
        fn a_token_works_within_the_time_is_refused_after_it_and_works_again_after_a_sign_in_through_the_provider() {
            let (core, _) = workspace();
            member(&core, "Grace", false);
            let signed_in = admitted(&core, grace());
            let made = token(&core, &signed_in, "Backup script");

            core.advance(30 * DAY - 1);
            assert!(works(&core, &made));
            assert_eq!(made.token.stopped_since, None);

            core.advance(1);
            assert!(!works(&core, &made));
            assert_eq!(stopped_message(&core, &made.value).as_deref(), Some(STOPPED), "the caller is told why and what to do");

            core.advance(10 * DAY);
            admitted(&core, grace());
            assert!(works(&core, &made), "nothing was revoked");
            core.advance(30 * DAY - 1);
            assert!(works(&core, &made), "the time counts from the last sign-in");
        }

        #[test]
        fn a_refused_use_is_not_remembered_as_the_tokens_last() {
            let (core, _) = workspace();
            member(&core, "Grace", false);
            let signed_in = admitted(&core, grace());
            let made = token(&core, &signed_in, "Backup script");

            core.advance(30 * DAY);
            assert!(!works(&core, &made));

            let listed = list_tokens(&core, &signed_in, TokensOf::default()).unwrap().output.tokens;
            assert_eq!(listed[0].last_used_at, None);
        }

        #[test]
        fn while_nothing_is_set_no_token_ever_stops() {
            let core = with_provider();
            let admin = ada(&core);
            member(&core, "Grace", false);
            let signed_in = admitted(&core, grace());
            let made = token(&core, &signed_in, "Backup script");
            assert_eq!(get_sign_in_settings(&core, &admin, Nothing {}).unwrap().output.tokens_need_sign_in_days, None);

            core.advance(5000 * DAY);
            assert!(works(&core, &made));

            // Set and taken back, it is as before.
            assert_eq!(need_sign_in(&core, &admin, Some(30)).tokens_need_sign_in_days, Some(30));
            assert!(!works(&core, &made));
            assert_eq!(need_sign_in(&core, &admin, None).tokens_need_sign_in_days, None);
            assert!(works(&core, &made));
        }

        #[test]
        fn a_guests_tokens_never_stop_though_the_guest_is_linked_to_the_provider() {
            let (core, _) = workspace();
            guest(&core, "Gus");
            let gus = admitted(&core, person("subject-gus", "guest-gus@example.org"));
            assert!(who(&core, &gus).guest);
            let made = token(&core, &gus, "Reader");

            core.advance(5000 * DAY);
            assert!(works(&core, &made));
        }

        #[test]
        fn the_tokens_of_a_member_who_never_signed_in_through_the_provider_never_stop() {
            let (core, _) = workspace();
            let with_password = member(&core, "Grace", false);
            let made = token(&core, &with_password, "Backup script");

            core.advance(5000 * DAY);
            assert!(works(&core, &made));
            assert_eq!(list_tokens(&core, &with_password, TokensOf::default()).unwrap().output.tokens[0].stopped_since, None);
        }

        #[test]
        fn a_standalone_agents_tokens_never_stop_though_a_linked_workspace_admin_made_them() {
            let (core, _) = workspace();
            let admin = admitted(&core, person("subject-ada", "ada@example.org"));
            let agent = create_agent(&core, &admin, NewAgent { name: "Importer".into() }).unwrap().output;
            let input = NewToken { name: "CI".into(), read_only: false, area_ids: None, expires_at: None, agent_id: Some(agent.id.clone()) };
            let made = create_token(&core, &admin, input).unwrap().output;
            let own = token(&core, &admin, "Ada's own");

            core.advance(30 * DAY);
            assert!(works(&core, &made));
            assert!(!works(&core, &own));
            // To list them she signs in with her password, which brings her own Tokens not back.
            let with_password = sign_in(&core, &Principal::Anonymous, None, password("ada@example.org")).unwrap();
            let SessionChange::Start(secret) = with_password.session else { panic!("no session") };
            let admin = principal_for_session(&core, &secret).unwrap();
            let listed = list_tokens(&core, &admin, TokensOf { agent_id: Some(agent.id) }).unwrap().output.tokens;
            assert_eq!(listed[0].stopped_since, None);
            assert!(!works(&core, &own));
        }

        #[test]
        fn without_the_providers_settings_no_token_stops_and_with_them_back_it_does_again() {
            let (mut core, admin) = workspace();
            member(&core, "Grace", false);
            let signed_in = admitted(&core, grace());
            let made = token(&core, &signed_in, "Backup script");
            core.advance(30 * DAY);
            assert!(!works(&core, &made));
            assert_eq!(tokens_need_sign_in_notice(&core).unwrap(), None);

            core.core.set_identity_provider(None);
            assert!(works(&core, &made));
            assert_eq!(get_sign_in_settings(&core, &admin, Nothing {}).unwrap().output.tokens_need_sign_in_days, None);
            assert!(tokens_need_sign_in_notice(&core).unwrap().is_some(), "whoever runs Turtle is told");
            assert_eq!(list_tokens(&core, &signed_in, TokensOf::default()).unwrap().output.tokens[0].stopped_since, None);

            core.core.set_identity_provider(Some(provider(false)));
            assert!(!works(&core, &made));
        }

        #[test]
        fn a_link_to_another_provider_than_the_one_set_up_stops_nothing() {
            let (mut core, _) = workspace();
            member(&core, "Grace", false);
            let signed_in = admitted(&core, grace());
            let made = token(&core, &signed_in, "Backup script");
            core.advance(30 * DAY);
            assert!(!works(&core, &made));

            let other = ProviderSettings { issuer: "https://other.example.org".into(), ..provider(false) };
            core.core.set_identity_provider(Some(other));
            assert!(works(&core, &made), "she never signed in through this provider");
        }

        #[test]
        fn the_member_and_a_workspace_admin_see_since_when_the_tokens_are_stopped() {
            let (core, admin) = workspace();
            member(&core, "Grace", false);
            let ken = member(&core, "Ken", false);
            let signed_in = admitted(&core, grace());
            let linked_at = core.now();
            token(&core, &signed_in, "Backup script");
            token(&core, &signed_in, "Notes app");
            token(&core, &ken, "Ken's script");

            core.advance(31 * DAY);
            let since = Some(linked_at + 30 * DAY);
            let own = list_tokens(&core, &signed_in, TokensOf::default()).unwrap().output.tokens;
            assert_eq!(own.iter().map(|token| token.stopped_since).collect::<Vec<_>>(), [since, since]);
            assert_eq!(token(&core, &signed_in, "Made while stopped").token.stopped_since, since);

            let all = list_members_tokens(&core, &admin, Nothing {}).unwrap().output.tokens;
            let seen: Vec<(&str, Option<i64>)> = all.iter().map(|entry| (entry.member.name.as_str(), entry.token.stopped_since)).collect();
            assert_eq!(seen, [("Grace", since), ("Grace", since), ("Grace", since), ("Ken", None)]);

            admitted(&core, grace());
            let own = list_tokens(&core, &signed_in, TokensOf::default()).unwrap().output.tokens;
            assert!(own.iter().all(|token| token.stopped_since.is_none()));
        }

        #[test]
        fn only_a_workspace_admin_sets_the_days_and_only_with_a_provider_and_a_sensible_number() {
            let core = with_provider();
            let admin = ada(&core);
            let grace = member(&core, "Grace", false);
            let days = |days| TokensNeedSignIn { days };

            assert_eq!(set_tokens_need_sign_in(&core, &grace, days(Some(30))).unwrap_err().kind(), "not_permitted");
            for wrong in [0, 3651] {
                let refused = set_tokens_need_sign_in(&core, &admin, days(Some(wrong))).unwrap_err();
                assert_eq!((refused.kind(), refused.message()), ("invalid_input", "Enter a number of days from 1 to 3650."));
            }
            assert_eq!(need_sign_in(&core, &admin, Some(1)).tokens_need_sign_in_days, Some(1));
            assert_eq!(need_sign_in(&core, &admin, Some(3650)).tokens_need_sign_in_days, Some(3650));

            let without = fresh();
            let admin = ada(&without);
            let refused = set_tokens_need_sign_in(&without, &admin, days(Some(30))).unwrap_err();
            assert_eq!(refused.kind(), "conflict");
            assert_eq!(refused.message(), "No Identity Provider is set up, so nobody can sign in through one to keep their Tokens working.");
            // Turning it off needs no provider.
            assert!(set_tokens_need_sign_in(&without, &admin, days(None)).is_ok());
        }

        #[test]
        fn one_day_is_told_as_one_day() {
            let core = with_provider();
            let admin = ada(&core);
            need_sign_in(&core, &admin, Some(1));
            member(&core, "Grace", false);
            let made = token(&core, &admitted(&core, grace()), "Backup script");
            core.advance(DAY);
            assert_eq!(
                stopped_message(&core, &made.value).unwrap(),
                "This Token is stopped, because the Member it acts for last signed in to Turtle with Example ID more than 1 day ago. It works again as soon as they sign in to Turtle with Example ID."
            );
        }

        mod connected_apps {
            use super::*;

            const CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";
            /// The worked example of RFC 7636, appendix B.
            const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
            const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

            /// The workspace, offering OAuth, with Grace signed in through
            /// the provider, and the ID of the app Claude.
            fn workspace_with_claude() -> (TestCore, Principal, String) {
                let (mut core, _) = workspace();
                core.core.set_public_url(Some(crate::public_url::PublicUrl::parse("https://turtle.example.org").unwrap()));
                member(&core, "Grace", false);
                let signed_in = admitted(&core, grace());
                let client = register_client(&core, NewClient { redirect_uris: vec![CALLBACK.into()], client_name: Some("Claude".into()) }).unwrap();
                (core, signed_in, client.id)
            }

            /// The code Grace allows Claude to exchange.
            fn allowed(core: &Core, signed_in: &Principal, client_id: &str) -> String {
                let answer = ConnectionAnswer {
                    client_id: client_id.into(),
                    redirect_uri: Some(CALLBACK.into()),
                    code_challenge: Some(CHALLENGE.into()),
                    code_challenge_method: Some("S256".into()),
                    state: None,
                    scope: None,
                    only_reading: false,
                    area_ids: None,
                    allow: true,
                };
                let redirect = answer_connection_request(core, signed_in, answer).unwrap().output.redirect_to;
                redirect.split_once("code=").unwrap().1.to_string()
            }

            fn exchange(core: &Core, client_id: &str, code: &str) -> Result<IssuedAccess, GrantRefusal> {
                let input = CodeExchange {
                    code: code.into(),
                    client_id: client_id.into(),
                    redirect_uri: Some(CALLBACK.into()),
                    code_verifier: VERIFIER.into(),
                };
                exchange_code(core, input)
            }

            fn refresh(core: &Core, client_id: &str, issued: &IssuedAccess) -> Result<IssuedAccess, GrantRefusal> {
                refresh_connection(core, RefreshExchange { refresh_token: issued.refresh_token.clone(), client_id: client_id.into() })
            }

            fn told(refused: Result<IssuedAccess, GrantRefusal>) -> String {
                match refused {
                    Err(GrantRefusal::Stopped(stopped)) => stopped.message(),
                    other => panic!("not refused as stopped: {other:?}"),
                }
            }

            #[test]
            fn a_connected_app_is_refused_after_the_time_cannot_renew_its_access_and_goes_on_after_a_sign_in() {
                let (core, signed_in, client_id) = workspace_with_claude();
                let issued = exchange(&core, &client_id, &allowed(&core, &signed_in, &client_id)).unwrap();
                assert!(principal_for_token(&core, &issued.access_token).unwrap().is_some());

                // A minute before the time is up it renews its access, which
                // then would last an hour.
                core.advance(30 * DAY - 60);
                let issued = refresh(&core, &client_id, &issued).unwrap();
                assert!(principal_for_token(&core, &issued.access_token).unwrap().is_some());

                core.advance(60);
                assert_eq!(stopped_message(&core, &issued.access_token).as_deref(), Some(STOPPED));
                assert_eq!(told(refresh(&core, &client_id, &issued)), STOPPED);

                admitted(&core, grace());
                let renewed = refresh(&core, &client_id, &issued).expect("the refresh token was not used up by the refusal");
                assert!(principal_for_token(&core, &renewed.access_token).unwrap().is_some());
            }

            #[test]
            fn an_app_connected_while_the_tokens_are_stopped_is_told_so_and_connects_once_the_member_has_signed_in() {
                let (core, signed_in, client_id) = workspace_with_claude();
                core.advance(30 * DAY);
                // Signed in with her password, which brings no Token back.
                let with_password = Principal::Member { id: "member-grace".into(), workspace_admin: false, session: None, token: None };
                let code = allowed(&core, &with_password, &client_id);

                assert_eq!(told(exchange(&core, &client_id, &code)), STOPPED);
                assert!(list_tokens(&core, &signed_in, TokensOf::default()).unwrap().output.tokens.is_empty(), "nothing was connected");

                admitted(&core, grace());
                let issued = exchange(&core, &client_id, &code).expect("the code was not used up by the refusal");
                assert!(principal_for_token(&core, &issued.access_token).unwrap().is_some());
            }
        }
    }

    #[test]
    fn with_password_sign_in_for_members_off_an_invitation_asks_for_no_password() {
        let (core, mailer) = fresh_with_mail(crate::mail::fake::FakeMailer::default());
        let mut core = core;
        core.core.set_identity_provider(Some(provider(false)));
        ada(&core);
        let admin = admitted(&core, person("subject-ada", "ada@example.org"));
        set_member_password_sign_in(&core, &admin, PasswordSignInSwitch { on: false }).unwrap();

        let before = mailer.sent().len();
        invite_member(&core, &admin, Invite { email: "new@example.org".into() }).unwrap();

        let mail = mailer.wait_for(before + 1).pop().unwrap();
        assert!(mail.body.contains("Sign in with Example ID here:"), "{}", mail.body);
        assert!(!mail.body.contains("password"), "{}", mail.body);
    }
}
