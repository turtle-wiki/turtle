//! Members of the Workspace: inviting them, managing them, and resetting
//! their passwords through single-use links. Turtle mails the links when it
//! sends mail; otherwise a Workspace Admin passes them on.

use super::accounts::{
    check_password, digest, hash_password, random_hex, read_member, start_session, valid_email, valid_name,
    InterfaceLanguage, Member, Nothing,
};
use super::permissions::Holder;
use super::{attempts, profiles, Catalogue, Client, Core, OpError, OpResult, Principal, Reply, SessionChange};
use crate::i18n;
use crate::mail::Mail;
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "invite_member",
        "Invites a person by email address with a single-use link that expires: Turtle mails it to them when it sends mail, and otherwise, or when that mail cannot be sent, returns it to pass on. Only for a Workspace Admin.",
        invite_member,
    );
    catalogue
        .add_from_client(
            "accept_invitation",
            "Accepts an invitation: the invited person sets name and password, becomes a Member and is signed in.",
            accept_invitation,
        )
        .browser_only = true;
    catalogue
        .add(
            "list_members",
            "Lists every Member and Guest by name, deactivated ones included, with Guests marked as such. Only for a Workspace Admin.",
            list_members,
        )
        .changes = false;
    catalogue.add(
        "deactivate_member",
        "Deactivates a Member or Guest: their sessions end at once and they can no longer sign in. Only for a Workspace Admin.",
        deactivate_member,
    );
    catalogue.add(
        "set_workspace_admin",
        "Makes a Member Workspace Admin, or takes that away. The last Workspace Admin keeps it, and a Guest can never be made one. Only for a Workspace Admin.",
        set_workspace_admin,
    );
    catalogue.add(
        "make_member",
        "Turns a Guest into a Member: they get a Personal Area, are reached by Grants to all Members, and keep the Grants they hold. A Member cannot be turned into a Guest. Only for a Workspace Admin.",
        make_member,
    );
    catalogue.add(
        "create_password_reset",
        "Creates a single-use link that lets a Member or Guest set a new password; it expires. Turtle mails it to them when it sends mail, and otherwise, or when that mail cannot be sent, returns it to pass on. Only for a Workspace Admin.",
        create_password_reset,
    );
    catalogue
        .add(
            "request_password_reset",
            "Mails a password reset link to the Member with this email address, if there is one. The answer is the same either way. Only when Turtle sends mail.",
            request_password_reset,
        )
        .browser_only = true;
    catalogue
        .add_from_client(
            "reset_password",
            "Sets a new password through a reset link, ends the Member's other sessions, revokes their Tokens, those of their connected apps among them, and signs them in. When Turtle sends mail, they are mailed that their password changed.",
            reset_password,
        )
        .browser_only = true;
}

/// How long an invitation link can be used.
pub const INVITATION_LIFETIME: i64 = 7 * 24 * 60 * 60;

/// How long a password reset link can be used.
pub const PASSWORD_RESET_LIFETIME: i64 = 24 * 60 * 60;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct NewPassword {
    /// The secret at the end of the reset link.
    pub secret: String,
    pub password: String,
}

/// How long after a reset link was mailed another is not, so asking again
/// and again does not flood a Member's mailbox.
pub const RESET_REQUEST_INTERVAL: i64 = 5 * 60;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ResetRequest {
    /// The email address of the account.
    pub email: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Invite {
    pub email: String,
}

/// A single-use link: mailed to the person it is for when Turtle sends mail,
/// and otherwise, or when that mail cannot be sent, returned for a Workspace
/// Admin to pass on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SingleUseLink {
    /// The address of the link, starting with a slash; it goes after the
    /// address Turtle is reached at. Absent when the link was mailed, so
    /// only the person it is for holds it.
    pub address: Option<String>,
    /// The email address the link was mailed to; absent when it is to be
    /// passed on.
    pub mailed_to: Option<String>,
    /// The email address Turtle tried to mail the link to but could not;
    /// the link is then to be passed on.
    pub mail_failed_to: Option<String>,
    /// When the link stops working, in seconds since the Unix epoch.
    pub expires_at: i64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Joining {
    /// The secret at the end of the invitation link.
    pub secret: String,
    pub name: String,
    pub password: String,
}

/// A Member or Guest as a Workspace Admin sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MemberEntry {
    pub id: String,
    pub name: String,
    pub email: String,
    pub workspace_admin: bool,
    /// An outside person invited to chosen Areas or Subtrees.
    pub guest: bool,
    /// False once the Member has been deactivated.
    pub active: bool,
    /// The address their Profile picture is shown from; absent without one.
    pub picture: Option<String>,
    /// Whether they are deactivated and their Personal Area holds Pages or
    /// Folders, which `hand_over_personal_area` can move to another Area.
    /// What it holds is never shown. Always false for an active Member,
    /// whose Personal Area is theirs alone.
    pub personal_area_to_hand_over: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MemberList {
    pub members: Vec<MemberEntry>,
}

pub fn list_members(core: &Core, principal: &Principal, _: Nothing) -> OpResult<MemberList> {
    require_workspace_admin(principal)?;
    let db = core.db();
    let mut statement = db.prepare(&format!(
        "SELECT {ENTRY_COLUMNS} FROM members ORDER BY name COLLATE NOCASE, id"
    ))?;
    let members = statement
        .query_map([], read_entry)?
        .collect::<Result<_, _>>()?;
    Ok(MemberList { members }.into())
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MemberId {
    pub id: String,
}

pub fn deactivate_member(core: &Core, principal: &Principal, input: MemberId) -> OpResult<MemberEntry> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    let target = member_entry(&transaction, &input.id)?;
    if target.workspace_admin && target.active {
        keep_one_workspace_admin(&transaction, &target.id)?;
    }
    if target.active {
        transaction.execute(
            "UPDATE members SET deactivated_at = ?1 WHERE id = ?2",
            rusqlite::params![core.now(), target.id],
        )?;
        transaction.execute("DELETE FROM sessions WHERE member_id = ?1", [&target.id])?;
        transaction.execute("DELETE FROM single_use_links WHERE member_id = ?1", [&target.id])?;
    }
    // Read again: being deactivated also tells whether their Personal Area
    // holds anything to hand over.
    let deactivated = member_entry(&transaction, &target.id)?;
    transaction.commit()?;
    core.access_changed();
    Ok(deactivated.into())
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetWorkspaceAdmin {
    /// The Member's ID.
    pub id: String,
    /// Whether they are to be Workspace Admin.
    pub workspace_admin: bool,
}

pub fn set_workspace_admin(
    core: &Core,
    principal: &Principal,
    input: SetWorkspaceAdmin,
) -> OpResult<MemberEntry> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    let target = member_entry(&transaction, &input.id)?;
    if input.workspace_admin && target.guest {
        return Err(OpError::Conflict(
            "A Guest cannot be made Workspace Admin. Make them a Member first.".into(),
        ));
    }
    if input.workspace_admin && !target.active {
        return Err(OpError::Conflict(
            "A deactivated Member cannot be made Workspace Admin.".into(),
        ));
    }
    if !input.workspace_admin && target.workspace_admin && target.active {
        keep_one_workspace_admin(&transaction, &target.id)?;
    }
    transaction.execute(
        "UPDATE members SET workspace_admin = ?1 WHERE id = ?2",
        rusqlite::params![input.workspace_admin, target.id],
    )?;
    transaction.commit()?;
    core.access_changed();
    Ok(MemberEntry {
        workspace_admin: input.workspace_admin,
        ..target
    }
    .into())
}

pub fn make_member(core: &Core, principal: &Principal, input: MemberId) -> OpResult<MemberEntry> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    let target = member_entry(&transaction, &input.id)?;
    if !target.guest {
        return Err(OpError::Conflict("This person already is a Member.".into()));
    }
    if !target.active {
        return Err(OpError::Conflict("A deactivated Guest cannot be made a Member.".into()));
    }
    transaction.execute("UPDATE members SET guest = 0 WHERE id = ?1", [&target.id])?;
    super::areas::create_personal_area(&transaction, &target.id, core.now())?;
    transaction.commit()?;
    // Grants to all Members reach them from now on.
    core.access_changed();
    Ok(MemberEntry { guest: false, ..target }.into())
}

pub fn invite_member(core: &Core, principal: &Principal, input: Invite) -> OpResult<SingleUseLink> {
    require_workspace_admin(principal)?;
    let email = valid_email(&input.email)?;
    let Principal::Member { id: inviter, .. } = principal else {
        unreachable!("only a Member is Workspace Admin")
    };
    let db = core.db();
    let taken: Option<bool> = db
        .query_row("SELECT guest FROM members WHERE email = ?1", [&email], |row| row.get(0))
        .optional()?;
    match taken {
        Some(true) => {
            return Err(OpError::Conflict(
                "This email address belongs to a Guest. Make them a Member instead.".into(),
            ))
        }
        Some(false) => {
            return Err(OpError::Conflict("There already is a Member with this email address.".into()))
        }
        None => {}
    }
    // Someone without an account yet gets the language of whoever invites
    // them, read before the invitation is stored so that a failed read
    // stores nothing.
    let language = super::accounts::chosen_language(&db, inviter)?.unwrap_or(InterfaceLanguage::En);
    let issued = issue_link(core, &db, LinkFor::Invitation(&email))?;
    let inviter: String = db.query_row("SELECT name FROM members WHERE id = ?1", [inviter], |row| row.get(0))?;
    // A Member invitation cannot be accepted with a password while password
    // sign-in for Members is off, so the mail does not ask for one.
    let provider = match core.identity_provider() {
        Some(provider) if !super::identity_provider::member_password_sign_in(core, &db)? => Some(provider.name.clone()),
        _ => None,
    };
    drop(db);
    let mail = |link: &str| {
        let body = match &provider {
            Some(provider) => i18n::text(
                language,
                "mail.invitation.body_provider",
                &[("inviter", &inviter), ("provider", provider), ("link", link)],
            ),
            None => i18n::text(language, "mail.invitation.body", &[("inviter", &inviter), ("link", link)]),
        };
        Mail { to: email.clone(), subject: i18n::text(language, "mail.invitation.subject", &[("inviter", &inviter)]), body }
    };
    Ok(deliver(core, issued, mail)?.into())
}

pub fn accept_invitation(core: &Core, _: &Principal, client: Client, input: Joining) -> OpResult<Member> {
    let name = valid_name(&input.name)?;
    check_password(&input.password)?;
    usable_link(core, client, &input.secret, "invitation")?;
    // Hashing is slow on purpose; it runs without holding the database.
    let password_hash = hash_password(&input.password)?;
    let id = random_hex(16)?;

    let mut db = core.db();
    let transaction = db.transaction()?;
    let secret_digest = digest(&input.secret);
    let to_member: Option<String> = transaction
        .query_row(
            "SELECT email FROM single_use_links WHERE id = ?1 AND kind = 'invitation' AND expires_at > ?2",
            rusqlite::params![secret_digest, core.now()],
            |row| row.get(0),
        )
        .optional()?;
    // A link that invites no Member may invite a Guest to an Area or Subtree.
    let (email, as_guest) = match to_member {
        Some(_) if !super::identity_provider::member_password_sign_in(core, &transaction)? => {
            return Err(members_use_the_provider(core));
        }
        Some(email) => {
            transaction.execute("DELETE FROM single_use_links WHERE id = ?1", [&secret_digest])?;
            (email, None)
        }
        None => {
            let accepted = super::guests::take_invitation(&transaction, &secret_digest, core.now())?
                .ok_or_else(unusable_link)?;
            (accepted.email.clone(), Some(accepted))
        }
    };
    let inserted = transaction.execute(
        "INSERT INTO members (id, email, name, password_hash, workspace_admin, guest, created_at)
         VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)
         ON CONFLICT (email) DO NOTHING",
        rusqlite::params![id, email, name, password_hash, as_guest.is_some(), core.now()],
    )?;
    if inserted == 0 {
        return Err(OpError::Conflict(
            "Someone has already joined with this email address. Sign in instead.".into(),
        ));
    }
    match &as_guest {
        // A Guest has no Personal Area, only the Grant they were invited with.
        Some(accepted) => {
            super::permissions::grant(&transaction, &accepted.node_id, &Holder::Member(id.clone()), accepted.role)?
        }
        None => super::areas::create_personal_area(&transaction, &id, core.now())?,
    }
    super::guests::grant_the_others(&transaction, &email, &id, core.now())?;
    let secret = start_session(core, &transaction, &id)?;
    transaction.commit()?;
    Ok(Reply {
        output: Member {
            id,
            name,
            email,
            workspace_admin: false,
            guest: as_guest.is_some(),
        },
        session: SessionChange::Start(secret),
    })
}

const ENTRY_COLUMNS: &str = "id, name, email, workspace_admin, deactivated_at IS NULL, picture_hash, guest,
     deactivated_at IS NOT NULL AND EXISTS (
         SELECT 1 FROM areas JOIN nodes ON nodes.area_id = areas.id
         WHERE areas.personal_member_id = members.id AND nodes.parent_id IS NOT NULL
     )";

fn read_entry(row: &rusqlite::Row) -> rusqlite::Result<MemberEntry> {
    let id: String = row.get(0)?;
    let picture_hash: Option<String> = row.get(5)?;
    Ok(MemberEntry {
        picture: profiles::picture_address(&id, picture_hash.as_deref()),
        id,
        name: row.get(1)?,
        email: row.get(2)?,
        workspace_admin: row.get(3)?,
        guest: row.get(6)?,
        active: row.get(4)?,
        personal_area_to_hand_over: row.get(7)?,
    })
}

fn member_entry(db: &Connection, id: &str) -> Result<MemberEntry, OpError> {
    db.query_row(
        &format!("SELECT {ENTRY_COLUMNS} FROM members WHERE id = ?1"),
        [id],
        read_entry,
    )
    .optional()?
    .ok_or_else(|| OpError::NotFound("There is no such Member.".into()))
}

/// The Member or Guest with this email address, deactivated or not.
pub(super) fn member_with_email(db: &Connection, email: &str) -> Result<MemberEntry, OpError> {
    let email = valid_email(email)?;
    db.query_row(
        &format!("SELECT {ENTRY_COLUMNS} FROM members WHERE email = ?1"),
        [&email],
        read_entry,
    )
    .optional()?
    .ok_or_else(|| OpError::NotFound(format!("No Member or Guest has the email address {email}.")))
}

/// Refuses to let a Workspace Admin go if no other active one would remain,
/// so somebody can always manage the Members.
fn keep_one_workspace_admin(db: &Connection, leaving: &str) -> Result<(), OpError> {
    let others: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM members
         WHERE workspace_admin = 1 AND deactivated_at IS NULL AND id != ?1)",
        [leaving],
        |row| row.get(0),
    )?;
    if others {
        Ok(())
    } else {
        Err(OpError::Conflict(
            "This is the last Workspace Admin. Make another Member Workspace Admin first.".into(),
        ))
    }
}

pub fn create_password_reset(core: &Core, principal: &Principal, input: MemberId) -> OpResult<SingleUseLink> {
    require_workspace_admin(principal)?;
    let db = core.db();
    let target = member_entry(&db, &input.id)?;
    if !target.active {
        return Err(OpError::Conflict(
            "A deactivated Member cannot sign in, so their password cannot be reset.".into(),
        ));
    }
    if !target.guest && !super::identity_provider::member_password_sign_in(core, &db)? {
        return Err(members_use_the_provider(core));
    }
    let issued = issue_link(core, &db, LinkFor::PasswordReset(&target.id))?;
    let language = super::accounts::chosen_language(&db, &target.id)?.unwrap_or(InterfaceLanguage::En);
    drop(db);
    Ok(deliver(core, issued, |link| reset_mail(&target.email, language, link))?.into())
}

pub fn request_password_reset(core: &Core, _: &Principal, input: ResetRequest) -> OpResult<()> {
    let Some(mailer) = core.mailer().cloned() else {
        return Err(OpError::NotPermitted(
            "Turtle does not send mail here. Ask a Workspace Admin for a password reset link.".into(),
        ));
    };
    let email = valid_email(&input.email)?;
    // Nothing in the answer, nor in how long it takes, tells the caller
    // whether the address has an account: every address takes the same
    // statement, which stores a link only for an active Member not mailed
    // one lately, and the mail goes out in the background.
    // While password sign-in for Members is off, only a Guest is mailed a link.
    let secret = random_hex(32)?;
    let now = core.now();
    let db = core.db();
    let members_may = super::identity_provider::member_password_sign_in(core, &db)?;
    let stored = db.execute(
        "INSERT INTO single_use_links (id, kind, email, member_id, created_at, expires_at)
         SELECT ?1, 'password_reset', NULL, members.id, ?3, ?4 FROM members
         WHERE members.email = ?2 AND members.deactivated_at IS NULL AND (members.guest OR ?6)
           AND NOT EXISTS (SELECT 1 FROM single_use_links
                           WHERE kind = 'password_reset' AND member_id = members.id AND created_at > ?5)",
        rusqlite::params![digest(&secret), email, now, now + PASSWORD_RESET_LIFETIME, now - RESET_REQUEST_INTERVAL, members_may],
    )?;
    // Read for every address alike, so the time it takes tells nothing either.
    let language: Option<String> = db
        .query_row("SELECT language FROM members WHERE email = ?1", [&email], |row| row.get(0))
        .optional()?
        .flatten();
    let language = language.as_deref().and_then(InterfaceLanguage::from_code).unwrap_or(InterfaceLanguage::En);
    drop(db);
    let link = full_address(core, &format!("/{RESET_PATH}/{secret}"))?;
    let mail = (stored == 1).then(|| reset_mail(&email, language, &link));
    let db = core.shared_db();
    let id = digest(&secret);
    std::thread::spawn(move || {
        if let Err(error) = mail.map_or(Ok(()), |mail| mailer.send(&mail)) {
            eprintln!("mailing a password reset link failed: {error:#}");
            // Nobody holds the link, and while it is stored it keeps the
            // Member from asking for another.
            if let Err(error) = db.lock().unwrap().execute("DELETE FROM single_use_links WHERE id = ?1", [&id]) {
                eprintln!("removing a password reset link that could not be mailed failed: {error:#}");
            }
        }
    });
    Ok(().into())
}

/// The mail that brings a Member a password reset link, in their language.
fn reset_mail(to: &str, language: InterfaceLanguage, link: &str) -> Mail {
    Mail {
        to: to.to_string(),
        subject: i18n::text(language, "mail.password_reset.subject", &[]),
        body: i18n::text(language, "mail.password_reset.body", &[("link", link)]),
    }
}

pub fn reset_password(core: &Core, _: &Principal, client: Client, input: NewPassword) -> OpResult<Member> {
    check_password(&input.password)?;
    usable_link(core, client, &input.secret, "password_reset")?;
    // Hashing is slow on purpose; it runs without holding the database.
    let password_hash = hash_password(&input.password)?;

    let mut db = core.db();
    let transaction = db.transaction()?;
    let members_may = super::identity_provider::member_password_sign_in(core, &transaction)?;
    let member = transaction
        .query_row(
            "SELECT members.id, members.name, members.email, members.workspace_admin, members.guest
             FROM single_use_links JOIN members ON members.id = single_use_links.member_id
             WHERE single_use_links.id = ?1 AND single_use_links.kind = 'password_reset' AND single_use_links.expires_at > ?2
               AND members.deactivated_at IS NULL",
            rusqlite::params![digest(&input.secret), core.now()],
            read_member,
        )
        .optional()?
        // While password sign-in for Members is off, only a Guest's link works.
        .filter(|member| member.guest || members_may)
        .ok_or_else(unusable_link)?;
    // This link and any other reset link for the Member stop working.
    transaction.execute(
        "DELETE FROM single_use_links WHERE kind = 'password_reset' AND member_id = ?1",
        [&member.id],
    )?;
    transaction.execute(
        "UPDATE members SET password_hash = ?1 WHERE id = ?2",
        rusqlite::params![password_hash, member.id],
    )?;
    // Whoever is signed in with the old password is signed out, and what
    // they may have left behind to get back in, a Token or a connected app,
    // stops working with it.
    transaction.execute("DELETE FROM sessions WHERE member_id = ?1", [&member.id])?;
    super::tokens::revoke_tokens_of(&transaction, &member.id)?;
    let secret = start_session(core, &transaction, &member.id)?;
    transaction.commit()?;
    drop(db);
    core.access_changed();
    super::accounts::tell_password_changed(core, &member.id);
    Ok(Reply {
        output: member,
        session: SessionChange::Start(secret),
    })
}

/// Who a single-use link is for.
enum LinkFor<'a> {
    /// The person with this email address, to join as a Member.
    Invitation(&'a str),
    /// The Member with this ID, to set a new password.
    PasswordReset(&'a str),
}

/// A single-use link just stored, before it is mailed or returned.
pub(super) struct IssuedLink {
    /// Its address after the public URL, starting with a slash.
    pub(super) address: String,
    /// What the database keeps in place of its secret.
    pub(super) id: String,
    pub(super) expires_at: i64,
}

/// Where a password reset link leads, after the public URL.
const RESET_PATH: &str = "reset-password";

/// The whole address of a link, for a mail.
pub(super) fn full_address(core: &Core, address: &str) -> Result<String, OpError> {
    let public_url = core
        .public_url()
        .ok_or_else(|| anyhow::anyhow!("Turtle sends mail but has no public URL to link to"))?;
    Ok(format!("{public_url}{address}"))
}

/// Mails a link to the person it is for when Turtle sends mail, or else
/// returns it to pass on. When its mail cannot be sent, the link is returned
/// too, so the Workspace Admin can still get it to them.
pub(super) fn deliver(core: &Core, issued: IssuedLink, mail: impl FnOnce(&str) -> Mail) -> Result<SingleUseLink, OpError> {
    let to_pass_on = |mail_failed_to| SingleUseLink {
        address: Some(issued.address.clone()),
        mailed_to: None,
        mail_failed_to,
        expires_at: issued.expires_at,
    };
    let Some(mailer) = core.mailer() else {
        return Ok(to_pass_on(None));
    };
    let link = match full_address(core, &issued.address) {
        Ok(link) => link,
        Err(error) => {
            // Nobody will hold the link, and a stored reset link keeps the
            // Member from asking for another.
            let db = core.db();
            db.execute("DELETE FROM single_use_links WHERE id = ?1", [&issued.id])?;
            super::guests::discard(&db, &issued.id)?;
            return Err(error);
        }
    };
    let mail = mail(&link);
    if let Err(error) = mailer.send(&mail) {
        eprintln!("mailing a link failed: {error:#}");
        return Ok(to_pass_on(Some(mail.to)));
    }
    Ok(SingleUseLink {
        address: None,
        mailed_to: Some(mail.to),
        mail_failed_to: None,
        expires_at: issued.expires_at,
    })
}

/// Stores a new single-use link. Only a digest of its secret is kept, so
/// reading the database does not let anyone use it.
fn issue_link(core: &Core, db: &Connection, about: LinkFor) -> Result<IssuedLink, OpError> {
    let secret = random_hex(32)?;
    let now = core.now();
    let (kind, email, member_id, lifetime, path) = match about {
        LinkFor::Invitation(email) => ("invitation", Some(email), None, INVITATION_LIFETIME, "join"),
        LinkFor::PasswordReset(id) => ("password_reset", None, Some(id), PASSWORD_RESET_LIFETIME, RESET_PATH),
    };
    let expires_at = now + lifetime;
    let id = digest(&secret);
    db.execute(
        "INSERT INTO single_use_links (id, kind, email, member_id, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![id, kind, email, member_id, now, expires_at],
    )?;
    Ok(IssuedLink {
        address: format!("/{path}/{secret}"),
        id,
        expires_at,
    })
}

/// Turns away a link of this kind that cannot be used, and anyone who has
/// tried too many such links lately, before a new password is hashed, so
/// made-up links cost no slow hash. Using the link checks it again.
fn usable_link(core: &Core, client: Client, secret: &str, kind: &str) -> Result<(), OpError> {
    let attempt = attempts::begin(core, client, None)?;
    let db = core.db();
    let usable = db
        .query_row(
            "SELECT 1 FROM single_use_links WHERE id = ?1 AND kind = ?2 AND expires_at > ?3",
            rusqlite::params![digest(secret), kind, core.now()],
            |_| Ok(()),
        )
        .optional()?
        .is_some()
        // An invitation link may also invite a Guest.
        || (kind == "invitation" && super::guests::is_usable(&db, &digest(secret), core.now())?);
    drop(db);
    if !usable {
        return Err(unusable_link());
    }
    attempt.succeeded();
    Ok(())
}

/// Why a Member gets no password while password sign-in for Members is off.
fn members_use_the_provider(core: &Core) -> OpError {
    let provider = core.identity_provider().map_or("the Identity Provider", |provider| provider.name.as_str());
    OpError::Conflict(format!("Members sign in with {provider} here, not with a password."))
}

fn unusable_link() -> OpError {
    OpError::NotPermitted(
        "This link has already been used or has expired. Ask whoever sent it for a new one.".into(),
    )
}

/// Only a Workspace Admin manages Members.
pub(super) fn require_workspace_admin(principal: &Principal) -> Result<(), OpError> {
    super::require_workspace_admin(principal, "Only a Workspace Admin can manage Members.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::accounts::{get_session, principal_for_session, sign_in, Credentials};
    use crate::ops::profiles::{set_profile_picture, NewProfilePicture};
    use crate::mail::fake::FakeMailer;
    use crate::mail::Mail;
    use crate::ops::testing::{fresh, fresh_with_mail, member};
    use crate::ops::{Reply, SessionChange};

    /// The secret at the end of a link's address.
    fn secret_of(link: &SingleUseLink) -> String {
        let address = link.address.as_deref().expect("the link was returned, not mailed");
        address.rsplit('/').next().unwrap().to_string()
    }

    /// The link a mail holds, as a link a Workspace Admin would get.
    fn link_in(mail: &Mail) -> SingleUseLink {
        let link = mail
            .body
            .split_whitespace()
            .find(|word| word.starts_with("https://turtle.example.org/"))
            .expect("the mail holds a link to Turtle");
        SingleUseLink {
            address: Some(link.trim_start_matches("https://turtle.example.org").to_string()),
            mailed_to: None,
            mail_failed_to: None,
            expires_at: 0,
        }
    }

    fn signed_in<T>(core: &Core, reply: &Reply<T>) -> Principal {
        let SessionChange::Start(secret) = &reply.session else {
            panic!("no session was started");
        };
        principal_for_session(core, secret).unwrap()
    }

    fn joining(link: &SingleUseLink, name: &str) -> Joining {
        Joining {
            secret: secret_of(link),
            name: name.into(),
            password: "a long enough password".into(),
        }
    }

    #[test]
    fn an_invited_person_sets_name_and_password_and_is_signed_in_as_a_member() {
        let core = fresh();
        let admin = member(&core, "Ada", true);

        let link = invite_member(&core, &admin, Invite { email: "Grace@Example.org".into() })
            .unwrap()
            .output;
        assert!(secret_of(&link).len() > 16);
        assert!(link.address.as_deref().unwrap().starts_with("/join/"), "{link:?}");
        assert_eq!(link.mailed_to, None);

        let joined = accept_invitation(&core, &Principal::Anonymous, None, joining(&link, "Grace Hopper")).unwrap();
        assert_eq!(joined.output.name, "Grace Hopper");
        assert_eq!(joined.output.email, "grace@example.org");
        assert!(!joined.output.workspace_admin);
        let grace = signed_in(&core, &joined);
        let session = get_session(&core, &grace, Nothing {}).unwrap();
        assert_eq!(session.output.member, Some(joined.output));
    }

    #[test]
    fn an_invitation_link_works_once_and_not_after_it_expires() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let invite = |email: &str| {
            invite_member(&core, &admin, Invite { email: email.into() }).unwrap().output
        };

        let used = invite("grace@example.org");
        accept_invitation(&core, &Principal::Anonymous, None, joining(&used, "Grace")).unwrap();
        let again = accept_invitation(&core, &Principal::Anonymous, None, joining(&used, "Mallory")).unwrap_err();
        assert_eq!(again.kind(), "not_permitted");

        let late = invite("linus@example.org");
        core.advance(INVITATION_LIFETIME + 1);
        let expired = accept_invitation(&core, &Principal::Anonymous, None, joining(&late, "Linus")).unwrap_err();
        assert_eq!(expired.kind(), "not_permitted");

        let made_up = SingleUseLink { address: Some("/join/0123".into()), mailed_to: None, mail_failed_to: None, expires_at: 0 };
        let unknown = accept_invitation(&core, &Principal::Anonymous, None, joining(&made_up, "Eve")).unwrap_err();
        assert_eq!(unknown.kind(), "not_permitted");
    }

    fn entry(id: &str, name: &str, workspace_admin: bool, active: bool) -> MemberEntry {
        MemberEntry {
            id: id.into(),
            name: name.into(),
            email: format!("{id}@example.org"),
            workspace_admin,
            guest: false,
            active,
            picture: None,
            personal_area_to_hand_over: false,
        }
    }

    #[test]
    fn the_members_list_shows_each_members_picture() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        // A PNG of one green pixel.
        let content = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
        let set = set_profile_picture(&core, &ken, NewProfilePicture { content: content.into() }).unwrap();

        let list = list_members(&core, &admin, Nothing {}).unwrap().output;
        let pictures: Vec<_> = list.members.into_iter().map(|entry| entry.picture).collect();
        assert_eq!(pictures, [None, set.output.picture]);
    }

    #[test]
    fn a_workspace_admin_lists_the_members_by_name() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        member(&core, "Charles", false);
        member(&core, "Barbara", false);

        let list = list_members(&core, &admin, Nothing {}).unwrap().output;
        assert_eq!(
            list.members,
            [
                entry("member-ada", "Ada", true, true),
                entry("member-barbara", "Barbara", false, true),
                entry("member-charles", "Charles", false, true),
            ]
        );
    }

    #[test]
    fn a_member_who_joins_gets_a_personal_area_that_outlasts_deactivation() {
        use crate::ops::areas::{get_area, AreaId};
        use crate::ops::tree::{create_page, get_tree, NewEntry, TreeOfArea};
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let joined = grace_joins(&core, &ada);
        let grace = signed_in(&core, &joined);
        let personal = crate::ops::testing::personal_area(&core, &grace);
        let note = NewEntry { area_id: personal.clone(), parent_id: None, title: "Ideas".into() };
        create_page(&core, &grace, note.into()).unwrap();

        deactivate_member(&core, &ada, MemberId { id: joined.output.id.clone() }).unwrap();
        let hidden = get_area(&core, &ada, AreaId { id: personal.clone() }).unwrap_err();
        assert_eq!(hidden.kind(), "not_found");

        // Nothing reactivates a Member yet; this is what it will undo.
        core.db().execute("UPDATE members SET deactivated_at = NULL WHERE id = ?1", [&joined.output.id]).unwrap();
        let back = grace_signs_in(&core).unwrap();
        let grace = signed_in(&core, &back);
        assert_eq!(crate::ops::testing::personal_area(&core, &grace), personal);
        let tree = get_tree(&core, &grace, TreeOfArea { area_id: personal }).unwrap().output;
        let titles: Vec<_> = tree.entries.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, ["Ideas"]);
    }

    /// Invites Grace and lets her join; returns the reply that signed her in.
    fn grace_joins(core: &Core, admin: &Principal) -> Reply<Member> {
        let link = invite_member(core, admin, Invite { email: "grace@example.org".into() })
            .unwrap()
            .output;
        accept_invitation(core, &Principal::Anonymous, None, joining(&link, "Grace")).unwrap()
    }

    fn grace_signs_in(core: &Core) -> Result<Reply<Member>, OpError> {
        let credentials = Credentials {
            email: "grace@example.org".into(),
            password: "a long enough password".into(),
        };
        sign_in(core, &Principal::Anonymous, None, credentials)
    }

    #[test]
    fn a_deactivated_member_is_signed_out_at_once_and_cannot_sign_in_again() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let joined = grace_joins(&core, &admin);
        let other_session = grace_signs_in(&core).unwrap();

        deactivate_member(&core, &admin, MemberId { id: joined.output.id.clone() }).unwrap();

        assert_eq!(signed_in(&core, &joined), Principal::Anonymous);
        assert_eq!(signed_in(&core, &other_session), Principal::Anonymous);
        assert_eq!(grace_signs_in(&core).unwrap_err().kind(), "not_permitted");
        let list = list_members(&core, &admin, Nothing {}).unwrap().output;
        let grace = list.members.iter().find(|entry| entry.id == joined.output.id).unwrap();
        assert!(!grace.active);
    }

    fn admin_change(id: &str, workspace_admin: bool) -> SetWorkspaceAdmin {
        SetWorkspaceAdmin { id: id.into(), workspace_admin }
    }

    #[test]
    fn a_promoted_member_is_workspace_admin_at_once_and_can_be_demoted_again() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let joined = grace_joins(&core, &admin);
        let id = joined.output.id.clone();

        let promoted = set_workspace_admin(&core, &admin, admin_change(&id, true)).unwrap();
        assert!(promoted.output.workspace_admin);
        // Her open session acts with the new standing, without signing in again.
        let grace = signed_in(&core, &joined);
        assert!(list_members(&core, &grace, Nothing {}).is_ok());

        set_workspace_admin(&core, &admin, admin_change(&id, false)).unwrap();
        let refused = list_members(&core, &signed_in(&core, &joined), Nothing {}).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
    }

    #[test]
    fn the_last_workspace_admin_can_be_neither_deactivated_nor_demoted() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        member(&core, "Barbara", true);

        deactivate_member(&core, &ada, MemberId { id: "member-barbara".into() }).unwrap();
        let deactivated = deactivate_member(&core, &ada, MemberId { id: "member-ada".into() }).unwrap_err();
        let demoted = set_workspace_admin(&core, &ada, admin_change("member-ada", false)).unwrap_err();
        assert_eq!(deactivated.kind(), "conflict");
        assert_eq!(demoted.kind(), "conflict");
        let list = list_members(&core, &ada, Nothing {}).unwrap().output;
        assert_eq!(list.members[0], entry("member-ada", "Ada", true, true));
    }

    #[test]
    fn a_deactivated_member_cannot_be_promoted() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        member(&core, "Barbara", false);
        deactivate_member(&core, &admin, MemberId { id: "member-barbara".into() }).unwrap();

        let refused = set_workspace_admin(&core, &admin, admin_change("member-barbara", true)).unwrap_err();
        assert_eq!(refused.kind(), "conflict");
    }

    fn new_password(link: &SingleUseLink) -> NewPassword {
        NewPassword {
            secret: secret_of(link),
            password: "an even better password".into(),
        }
    }

    #[test]
    fn a_member_who_forgot_their_password_sets_a_new_one_through_a_reset_link() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let joined = grace_joins(&core, &admin);

        let link = create_password_reset(&core, &admin, MemberId { id: joined.output.id.clone() })
            .unwrap()
            .output;
        assert!(link.address.as_deref().unwrap().starts_with("/reset-password/"), "{link:?}");
        let reset = reset_password(&core, &Principal::Anonymous, None, new_password(&link)).unwrap();

        assert_eq!(reset.output, joined.output);
        assert_ne!(signed_in(&core, &reset), Principal::Anonymous);
        // Whoever knew the old password is signed out.
        assert_eq!(signed_in(&core, &joined), Principal::Anonymous);
        assert_eq!(grace_signs_in(&core).unwrap_err().kind(), "not_permitted");
        let credentials = Credentials {
            email: "grace@example.org".into(),
            password: "an even better password".into(),
        };
        assert!(sign_in(&core, &Principal::Anonymous, None, credentials).is_ok());
    }

    #[test]
    fn a_common_password_is_refused_when_joining_and_when_resetting() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let common = "Q1W2E3R4T5Y6";
        let refusal = "This password is one of the most common or breached ones. Choose another.";

        let invitation = invite_member(&core, &admin, Invite { email: "grace@example.org".into() }).unwrap().output;
        let joining_with = |password: &str| Joining { password: password.into(), ..joining(&invitation, "Grace") };
        let refused = accept_invitation(&core, &Principal::Anonymous, None, joining_with(common)).unwrap_err();
        assert_eq!((refused.kind(), refused.message()), ("invalid_input", refusal));
        let joined = accept_invitation(&core, &Principal::Anonymous, None, joining_with("a long enough password")).unwrap();

        let link = create_password_reset(&core, &admin, MemberId { id: joined.output.id.clone() }).unwrap().output;
        let resetting_with = |password: &str| NewPassword { password: password.into(), ..new_password(&link) };
        let refused = reset_password(&core, &Principal::Anonymous, None, resetting_with(common)).unwrap_err();
        assert_eq!((refused.kind(), refused.message()), ("invalid_input", refusal));
        reset_password(&core, &Principal::Anonymous, None, resetting_with("an even better password")).unwrap();
    }

    #[test]
    fn a_reset_link_works_once_and_not_after_it_expires() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let joined = grace_joins(&core, &admin);
        let reset_link = || {
            create_password_reset(&core, &admin, MemberId { id: joined.output.id.clone() })
                .unwrap()
                .output
        };

        let used = reset_link();
        reset_password(&core, &Principal::Anonymous, None, new_password(&used)).unwrap();
        let again = reset_password(&core, &Principal::Anonymous, None, new_password(&used)).unwrap_err();
        assert_eq!(again.kind(), "not_permitted");

        let late = reset_link();
        core.advance(PASSWORD_RESET_LIFETIME + 1);
        let expired = reset_password(&core, &Principal::Anonymous, None, new_password(&late)).unwrap_err();
        assert_eq!(expired.kind(), "not_permitted");
    }

    /// A Token `owner` makes by hand, as its value.
    fn token_of(core: &Core, owner: &Principal) -> String {
        use crate::ops::tokens::{create_token, NewToken};
        let token = NewToken { name: "Backup script".into(), read_only: false, area_ids: None, expires_at: None, agent_id: None };
        create_token(core, owner, token).unwrap().output.value
    }

    fn acts(core: &Core, token: &str) -> bool {
        crate::ops::tokens::principal_for_token(core, token).unwrap().is_some()
    }

    #[test]
    fn a_reset_link_that_cannot_be_used_revokes_no_token() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let kens_token = token_of(&core, &ken);
        let reset_link = || create_password_reset(&core, &admin, MemberId { id: "member-ken".into() }).unwrap().output;
        let refused = |link: &SingleUseLink| {
            let refused = reset_password(&core, &Principal::Anonymous, None, new_password(link)).unwrap_err();
            assert_eq!(refused.message(), unusable_link().message());
        };

        refused(&made_up(RESET_PATH, 1));
        refused(&invite_member(&core, &admin, Invite { email: "grace@example.org".into() }).unwrap().output);
        let late = reset_link();
        core.advance(PASSWORD_RESET_LIFETIME + 1);
        refused(&late);
        assert!(acts(&core, &kens_token));

        let for_someone_deactivated = reset_link();
        deactivate_member(&core, &admin, MemberId { id: "member-ken".into() }).unwrap();
        refused(&for_someone_deactivated);
        // Nothing reactivates a Member yet; done by hand, their Token is still theirs.
        core.db().execute("UPDATE members SET deactivated_at = NULL WHERE id = 'member-ken'", []).unwrap();
        assert!(acts(&core, &kens_token));
    }

    #[test]
    fn a_used_reset_link_tried_again_revokes_no_token_made_since() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let link = create_password_reset(&core, &admin, MemberId { id: "member-ken".into() }).unwrap().output;
        reset_password(&core, &Principal::Anonymous, None, new_password(&link)).unwrap();
        let made_since = token_of(&core, &ken);

        reset_password(&core, &Principal::Anonymous, None, new_password(&link)).unwrap_err();

        assert!(acts(&core, &made_since));
    }

    #[test]
    fn a_reset_link_asked_for_by_mail_revokes_the_tokens_of_whoever_sets_the_password_and_nobody_elses() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let ken = member(&core, "Ken", false);
        let gus = crate::ops::testing::guest(&core, "Gus");
        let (kens_token, guss_token) = (token_of(&core, &ken), token_of(&core, &gus));

        asks_for_reset(&core, "guest-gus@example.org").unwrap();
        let sent = mailer.wait_for(1);
        reset_password(&core, &Principal::Anonymous, None, new_password(&link_in(&sent[0]))).unwrap();

        assert!(!acts(&core, &guss_token));
        assert!(acts(&core, &kens_token));
    }

    fn from(address: &str) -> Option<std::net::IpAddr> {
        Some(address.parse().unwrap())
    }

    fn made_up(path: &str, number: usize) -> SingleUseLink {
        SingleUseLink { address: Some(format!("/{path}/{number:064x}")), mailed_to: None, mail_failed_to: None, expires_at: 0 }
    }

    #[test]
    fn after_twenty_made_up_invitation_links_from_a_client_even_a_real_one_is_refused_for_a_while() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let real = invite_member(&core, &admin, Invite { email: "grace@example.org".into() }).unwrap().output;
        for number in 0..20 {
            let guess = joining(&made_up("join", number), "Eve");
            let failed = accept_invitation(&core, &Principal::Anonymous, from("203.0.113.7"), guess).unwrap_err();
            assert_eq!(failed.message(), unusable_link().message());
        }

        let refused =
            accept_invitation(&core, &Principal::Anonymous, from("203.0.113.7"), joining(&real, "Grace")).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        assert_eq!(refused.message(), "Too many attempts failed. Try again in 15 minutes.");
        // Another client is not held up, and the link still works later.
        let other = invite_member(&core, &admin, Invite { email: "linus@example.org".into() }).unwrap().output;
        accept_invitation(&core, &Principal::Anonymous, from("203.0.113.8"), joining(&other, "Linus")).unwrap();
        core.advance(15 * 60);
        accept_invitation(&core, &Principal::Anonymous, from("203.0.113.7"), joining(&real, "Grace")).unwrap();
    }

    #[test]
    fn after_twenty_made_up_reset_links_from_a_client_even_a_real_one_is_refused_for_a_while() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let joined = grace_joins(&core, &admin);
        let real = create_password_reset(&core, &admin, MemberId { id: joined.output.id.clone() }).unwrap().output;
        for number in 0..20 {
            let guess = new_password(&made_up(RESET_PATH, number));
            let failed = reset_password(&core, &Principal::Anonymous, from("203.0.113.7"), guess).unwrap_err();
            assert_eq!(failed.message(), unusable_link().message());
        }

        let refused = reset_password(&core, &Principal::Anonymous, from("203.0.113.7"), new_password(&real)).unwrap_err();
        assert_eq!(refused.message(), "Too many attempts failed. Try again in 15 minutes.");
        reset_password(&core, &Principal::Anonymous, from("203.0.113.8"), new_password(&real)).unwrap();
    }

    #[test]
    fn using_a_link_successfully_does_not_count_as_a_failure() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        for number in 0..19 {
            let guess = joining(&made_up("join", number), "Eve");
            accept_invitation(&core, &Principal::Anonymous, from("203.0.113.7"), guess).unwrap_err();
        }
        for name in ["Grace", "Linus", "Ken"] {
            let link = invite_member(&core, &admin, Invite { email: format!("{name}@example.org") }).unwrap().output;
            accept_invitation(&core, &Principal::Anonymous, from("203.0.113.7"), joining(&link, name)).unwrap();
        }

        let twentieth = joining(&made_up("join", 99), "Eve");
        let failed = accept_invitation(&core, &Principal::Anonymous, from("203.0.113.7"), twentieth).unwrap_err();
        assert_eq!(failed.message(), unusable_link().message());
    }

    #[test]
    fn an_invitation_link_does_not_reset_a_password() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let invitation = invite_member(&core, &admin, Invite { email: "grace@example.org".into() })
            .unwrap()
            .output;
        let refused = reset_password(&core, &Principal::Anonymous, None, new_password(&invitation)).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
    }

    #[test]
    fn members_who_are_not_workspace_admin_cannot_manage_members() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let barbara = member(&core, "Barbara", false);
        let catalogue = crate::ops::catalogue();
        let attempts = [
            ("invite_member", serde_json::json!({ "email": "eve@example.org" })),
            ("list_members", serde_json::json!({})),
            ("deactivate_member", serde_json::json!({ "id": "member-ada" })),
            ("set_workspace_admin", serde_json::json!({ "id": "member-barbara", "workspace_admin": true })),
            ("create_password_reset", serde_json::json!({ "id": "member-ada" })),
        ];
        for caller in [&barbara, &Principal::Anonymous] {
            for (operation, input) in &attempts {
                let refused = catalogue.call(&core, caller, operation, input.clone()).unwrap_err();
                assert_eq!(refused.kind(), "not_permitted", "{operation} as {caller:?}");
            }
        }
        let list = list_members(&core, &admin, Nothing {}).unwrap().output;
        assert_eq!(
            list.members,
            [entry("member-ada", "Ada", true, true), entry("member-barbara", "Barbara", false, true)]
        );
    }

    #[test]
    fn a_member_cannot_be_invited_twice() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let refused = invite_member(&core, &admin, Invite { email: "Member-Ada@example.org".into() }).unwrap_err();
        assert_eq!(refused.kind(), "conflict");
    }

    #[test]
    fn setting_a_new_password_cancels_the_other_reset_links() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let joined = grace_joins(&core, &admin);
        let id = MemberId { id: joined.output.id.clone() };
        let first = create_password_reset(&core, &admin, MemberId { id: id.id.clone() }).unwrap().output;
        let second = create_password_reset(&core, &admin, id).unwrap().output;

        reset_password(&core, &Principal::Anonymous, None, new_password(&second)).unwrap();
        let refused = reset_password(&core, &Principal::Anonymous, None, new_password(&first)).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
    }

    #[test]
    fn with_mail_an_invitation_is_mailed_to_the_invited_address_and_not_returned() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let admin = member(&core, "Ada", true);

        let invited = invite_member(&core, &admin, Invite { email: "Grace@Example.org".into() })
            .unwrap()
            .output;
        assert_eq!(invited.address, None);
        assert_eq!(invited.mailed_to.as_deref(), Some("grace@example.org"));

        let sent = mailer.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].to, "grace@example.org");
        assert!(sent[0].body.contains("Ada"), "the mail says who invites: {}", sent[0].body);
        let link = link_in(&sent[0]);
        assert!(link.address.as_deref().unwrap().starts_with("/join/"), "{link:?}");
        let joined = accept_invitation(&core, &Principal::Anonymous, None, joining(&link, "Grace")).unwrap();
        assert_eq!(joined.output.email, "grace@example.org");
    }

    #[test]
    fn with_mail_a_password_reset_a_workspace_admin_creates_is_mailed_to_the_member() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let admin = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let Principal::Member { id, .. } = &ken else { unreachable!() };

        let reset = create_password_reset(&core, &admin, MemberId { id: id.clone() }).unwrap().output;
        assert_eq!(reset.address, None);
        assert_eq!(reset.mailed_to.as_deref(), Some("member-ken@example.org"));

        let sent = mailer.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].to, "member-ken@example.org");
        let done = reset_password(&core, &Principal::Anonymous, None, new_password(&link_in(&sent[0]))).unwrap();
        assert_eq!(done.output.id, *id);
    }

    #[test]
    fn with_mail_a_password_set_through_a_reset_link_is_mailed_to_the_member() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let admin = member(&core, "Ada", true);
        member(&core, "Ken", false);
        let reset = create_password_reset(&core, &admin, MemberId { id: "member-ken".into() }).unwrap().output;
        let link = link_in(&mailer.sent()[0]);
        assert!(reset.mailed_to.is_some());

        reset_password(&core, &Principal::Anonymous, None, new_password(&link)).unwrap();

        let sent = mailer.wait_for(2);
        assert_eq!(sent[1].to, "member-ken@example.org");
        assert_eq!(sent[1].subject, "Your password for Turtle was changed");
        assert!(sent[1].body.contains("Workspace Admin"), "{}", sent[1].body);
    }

    #[test]
    fn when_an_invitation_cannot_be_mailed_the_workspace_admin_gets_the_link_to_pass_on() {
        let (core, mailer) = fresh_with_mail(FakeMailer::broken());
        let admin = member(&core, "Ada", true);

        let invited = invite_member(&core, &admin, Invite { email: "grace@example.org".into() })
            .unwrap()
            .output;
        assert_eq!(invited.mailed_to, None);
        assert_eq!(invited.mail_failed_to.as_deref(), Some("grace@example.org"));
        assert!(invited.address.as_deref().unwrap().starts_with("/join/"), "{invited:?}");
        assert_eq!(mailer.sent().len(), 1, "the mail was attempted");

        let joined = accept_invitation(&core, &Principal::Anonymous, None, joining(&invited, "Grace")).unwrap();
        assert_eq!(joined.output.email, "grace@example.org");
    }

    #[test]
    fn when_a_password_reset_cannot_be_mailed_the_workspace_admin_gets_the_link_to_pass_on() {
        let (core, _) = fresh_with_mail(FakeMailer::broken());
        let admin = member(&core, "Ada", true);
        member(&core, "Ken", false);

        let reset = create_password_reset(&core, &admin, MemberId { id: "member-ken".into() }).unwrap().output;
        assert_eq!(reset.mailed_to, None);
        assert_eq!(reset.mail_failed_to.as_deref(), Some("member-ken@example.org"));

        let done = reset_password(&core, &Principal::Anonymous, None, new_password(&reset)).unwrap();
        assert_eq!(done.output.id, "member-ken");
    }

    fn speaks(core: &Core, principal: &Principal, language: InterfaceLanguage) {
        let choice = crate::ops::accounts::LanguageChoice { language: Some(language) };
        crate::ops::accounts::set_language(core, principal, choice).unwrap();
    }

    #[test]
    fn an_invitation_is_in_the_language_of_the_member_who_sends_it() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let ada = member(&core, "Ada", true);
        speaks(&core, &ada, InterfaceLanguage::De);

        invite_member(&core, &ada, Invite { email: "grace@example.org".into() }).unwrap();

        let sent = mailer.sent();
        assert_eq!(sent[0].subject, "Ada lädt Sie zu Turtle ein");
        let link = link_in(&sent[0]);
        assert_eq!(
            sent[0].body,
            format!(
                "Ada lädt Sie ein, dem Workspace auf Turtle beizutreten.\n\n\
                 Hier Ihren Namen und Ihr Passwort wählen:\nhttps://turtle.example.org{}\n\n\
                 Der Link funktioniert einmal, innerhalb von sieben Tagen.\n",
                link.address.unwrap()
            )
        );
    }

    #[test]
    fn a_password_reset_is_in_the_language_of_the_member_it_is_for() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let ada = member(&core, "Ada", true);
        speaks(&core, &ada, InterfaceLanguage::De);
        let ken = member(&core, "Ken", false);
        speaks(&core, &ken, InterfaceLanguage::En);
        let lin = member(&core, "Lin", false);
        speaks(&core, &lin, InterfaceLanguage::De);
        member(&core, "Mo", false);

        create_password_reset(&core, &ada, MemberId { id: "member-ken".into() }).unwrap();
        create_password_reset(&core, &ada, MemberId { id: "member-mo".into() }).unwrap();
        asks_for_reset(&core, "member-lin@example.org").unwrap();

        let sent = mailer.wait_for(3);
        let subject_to = |to: &str| sent.iter().find(|mail| mail.to == to).unwrap().subject.clone();
        assert_eq!(subject_to("member-ken@example.org"), "Set a new password for Turtle");
        // Someone who follows their browser is written to in English.
        assert_eq!(subject_to("member-mo@example.org"), "Set a new password for Turtle");
        assert_eq!(subject_to("member-lin@example.org"), "Neues Passwort für Turtle festlegen");
    }

    #[test]
    fn a_password_reset_mail_says_that_tokens_and_connected_apps_stop_working() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let ada = member(&core, "Ada", true);
        member(&core, "Ken", false);
        let lin = member(&core, "Lin", false);
        speaks(&core, &lin, InterfaceLanguage::De);

        create_password_reset(&core, &ada, MemberId { id: "member-ken".into() }).unwrap();
        create_password_reset(&core, &ada, MemberId { id: "member-lin".into() }).unwrap();

        let sent = mailer.sent();
        assert_eq!(
            sent[0].body,
            format!(
                "A new password was requested for your account on Turtle.\n\n\
                 Choose it here:\nhttps://turtle.example.org{}\n\n\
                 The link works once, within 24 hours. \
                 With the new password your Tokens and connected apps stop working and have to be created or connected again. \
                 If you did not ask for it, ignore this mail: your password stays as it is.\n",
                link_in(&sent[0]).address.unwrap()
            )
        );
        assert_eq!(
            sent[1].body,
            format!(
                "Für Ihr Konto auf Turtle wurde ein neues Passwort angefordert.\n\n\
                 Hier wählen:\nhttps://turtle.example.org{}\n\n\
                 Der Link funktioniert einmal, innerhalb von 24 Stunden. \
                 Mit dem neuen Passwort funktionieren Ihre Tokens und verbundenen Apps nicht mehr und müssen neu erstellt oder verbunden werden. \
                 Wenn Sie es nicht angefordert haben, diese E-Mail ignorieren: Ihr Passwort bleibt, wie es ist.\n",
                link_in(&sent[1]).address.unwrap()
            )
        );
    }

    fn asks_for_reset(core: &Core, email: &str) -> Result<Reply<()>, OpError> {
        request_password_reset(core, &Principal::Anonymous, ResetRequest { email: email.into() })
    }

    #[test]
    fn with_mail_a_member_asks_for_a_reset_link_and_receives_it_by_mail() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        member(&core, "Ken", false);

        asks_for_reset(&core, " Member-Ken@Example.org ").unwrap();

        let sent = mailer.wait_for(1);
        assert_eq!(sent[0].to, "member-ken@example.org");
        let done = reset_password(&core, &Principal::Anonymous, None, new_password(&link_in(&sent[0]))).unwrap();
        assert_eq!(done.output.id, "member-ken");
    }

    #[test]
    fn asking_for_a_reset_for_an_unknown_or_deactivated_address_answers_alike_and_mails_nobody() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let admin = member(&core, "Ada", true);
        member(&core, "Ken", false);
        member(&core, "Barbara", false);
        deactivate_member(&core, &admin, MemberId { id: "member-barbara".into() }).unwrap();

        let unknown = asks_for_reset(&core, "nobody@example.org").unwrap();
        let deactivated = asks_for_reset(&core, "member-barbara@example.org").unwrap();
        let known = asks_for_reset(&core, "member-ken@example.org").unwrap();
        assert_eq!((unknown.output, &unknown.session), (known.output, &known.session));
        assert_eq!((deactivated.output, &deactivated.session), ((), &SessionChange::Keep));

        // Mail goes out in the background; once Ken's has, no other is coming.
        let sent = mailer.wait_for(1);
        let recipients: Vec<_> = sent.iter().map(|mail| mail.to.as_str()).collect();
        assert_eq!(recipients, ["member-ken@example.org"]);
    }

    #[test]
    fn asking_again_soon_after_sends_no_second_mail() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        member(&core, "Ken", false);

        asks_for_reset(&core, "member-ken@example.org").unwrap();
        mailer.wait_for(1);
        asks_for_reset(&core, "member-ken@example.org").unwrap();
        core.advance(RESET_REQUEST_INTERVAL + 1);
        asks_for_reset(&core, "member-ken@example.org").unwrap();

        assert_eq!(mailer.wait_for(2).len(), 2);
    }

    #[test]
    fn after_a_reset_mail_could_not_be_sent_asking_again_sends_one_at_once() {
        let (core, mailer) = fresh_with_mail(FakeMailer::broken());
        member(&core, "Ken", false);

        asks_for_reset(&core, "member-ken@example.org").unwrap();
        mailer.wait_for(1);
        mailer.repair();
        // The failed mail is noticed in the background, so the Member may
        // ask a few times before it is; the clock does not move meanwhile.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while mailer.sent().len() < 2 && std::time::Instant::now() < deadline {
            asks_for_reset(&core, "member-ken@example.org").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }

        let sent = mailer.wait_for(2);
        assert_eq!(sent.len(), 2, "exactly one mail after the failed one");
        let done = reset_password(&core, &Principal::Anonymous, None, new_password(&link_in(&sent[1]))).unwrap();
        assert_eq!(done.output.id, "member-ken");
    }

    #[test]
    fn without_mail_a_reset_cannot_be_asked_for() {
        let core = fresh();
        member(&core, "Ken", false);

        let refused = asks_for_reset(&core, "member-ken@example.org").unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
    }
}
