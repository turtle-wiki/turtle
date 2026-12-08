//! Guests: outside people an Admin of an Area, or of a Subtree with its own
//! Grants, invites by email address with Read or Write there.
//!
//! An invitation is a single-use link like a Member's, accepted the same way
//! (`members::accept_invitation`), but the account it creates is a Guest's:
//! no Personal Area, and the Grant it was invited with. Until it is accepted
//! it is listed with the Grants of its Area or Subtree.

use super::accounts::{digest, random_hex, valid_email};
use super::grants::{self, Grant, GrantHolder, Target};
use super::members::{self, IssuedLink, SingleUseLink, INVITATION_LIFETIME};
use super::permissions::{self, Holder, Role};
use super::accounts::InterfaceLanguage;
use super::{Catalogue, Core, OpError, OpResult, Principal};
use crate::i18n;
use crate::mail::Mail;
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "invite_guest",
        "Invites an outside person by email address as a Guest with Read or Write on an Area, or with entry_id on a Page or Folder that has its own Grants; a Guest never holds Admin. A new address gets a single-use link that expires: Turtle mails it when it sends mail, and otherwise, or when that mail cannot be sent, returns it to pass on. An address that already belongs to a Guest gets the Grant at once. An address of a Member is refused: give them a Grant instead. Needs the Admin Role on the Area, or on the Page or Folder.",
        invite_guest,
    );
    catalogue.add(
        "withdraw_guest_invitation",
        "Withdraws an invitation of a Guest that has not been accepted yet, as list_grants lists it, so its link stops working. Needs the Admin Role on the Area, or on the Page or Folder.",
        withdraw_guest_invitation,
    );
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GuestInvite {
    pub area_id: String,
    /// A Page or Folder of the Area with its own Grants; the Area itself if absent.
    #[serde(default)]
    pub entry_id: Option<String>,
    pub email: String,
    /// Read or Write; a Guest never holds Admin.
    pub role: Role,
}

/// What inviting a Guest did: sent a link to a new address, or gave the
/// Guest who already has the address the Grant.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GuestInvited {
    /// The invitation link, as invite_member gives one; absent when the
    /// address already belonged to a Guest.
    pub link: Option<SingleUseLink>,
    /// The Grant given at once to the Guest who already had the address;
    /// absent for a new invitation.
    pub grant: Option<Grant>,
}

/// An invitation of a Guest that has not been accepted yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GuestInvitation {
    pub id: String,
    pub email: String,
    /// The Role the Guest gets on accepting.
    pub role: Role,
    /// When its link stops working, in seconds since the Unix epoch.
    pub expires_at: i64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct WithdrawInvitation {
    pub area_id: String,
    /// A Page or Folder of the Area with its own Grants; the Area itself if absent.
    #[serde(default)]
    pub entry_id: Option<String>,
    pub invitation_id: String,
}

pub fn invite_guest(core: &Core, principal: &Principal, input: GuestInvite) -> OpResult<GuestInvited> {
    let mut db = core.db();
    let transaction = db.transaction()?;
    let target = grants::administered(&transaction, principal, &input.area_id, input.entry_id.as_deref())?;
    refuse_admin(input.role)?;
    let email = valid_email(&input.email)?;
    let inviter = name_of(&transaction, principal)?;
    let place = place_of(&transaction, &target)?;
    let existing = transaction
        .query_row(
            "SELECT id, name, guest, deactivated_at IS NULL, language FROM members WHERE email = ?1",
            [&email],
            |row| {
                let language: Option<String> = row.get(4)?;
                Ok(Account {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    guest: row.get(2)?,
                    active: row.get(3)?,
                    language: language.as_deref().and_then(InterfaceLanguage::from_code).unwrap_or(InterfaceLanguage::En),
                })
            },
        )
        .optional()?;
    match existing {
        Some(Account { guest: false, .. }) => Err(OpError::Conflict(
            "This email address belongs to a Member. Give them a Grant instead.".into(),
        )),
        Some(Account { active: false, .. }) => Err(OpError::Conflict(
            "Whoever this email address belongs to was deactivated, so they cannot be given a Role. Ask a Workspace Admin.".into(),
        )),
        Some(Account { id: member_id, name, language, .. }) => {
            permissions::grant(&transaction, &target.node_id, &Holder::Member(member_id.clone()), input.role)?;
            transaction.commit()?;
            drop(db);
            core.access_changed();
            tell_guest(core, &email, language, &inviter, &place, input.role);
            let grant = Grant {
                holder: GrantHolder::Member { member_id },
                name,
                role: input.role,
                area_admin: false,
                guest: true,
                group_members: None,
            };
            Ok(GuestInvited { link: None, grant: Some(grant) }.into())
        }
        None => {
            // A second invitation of the same address here replaces the first.
            transaction.execute(
                "DELETE FROM guest_invitations WHERE node_id = ?1 AND email = ?2",
                rusqlite::params![target.node_id, email],
            )?;
            let secret = random_hex(32)?;
            let now = core.now();
            let expires_at = now + INVITATION_LIFETIME;
            transaction.execute(
                "INSERT INTO guest_invitations (id, secret_digest, email, node_id, area_id, role, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                rusqlite::params![
                    random_hex(16)?,
                    digest(&secret),
                    email,
                    target.node_id,
                    target.area.id,
                    input.role.stored(),
                    now,
                    expires_at
                ],
            )?;
            // Someone without an account yet gets the language of whoever
            // invites them, read before the invitation is stored so that a
            // failed read stores nothing.
            let language = language_of(&transaction, principal)?;
            transaction.commit()?;
            drop(db);
            let issued = IssuedLink { address: format!("/join/{secret}"), id: digest(&secret), expires_at };
            let link = members::deliver(core, issued, |link| {
                let (place, can) = (in_words(language, &place), can(language, input.role));
                let values = [("inviter", inviter.as_str()), ("place", place.as_str()), ("can", can.as_str()), ("link", link)];
                Mail {
                    to: email.clone(),
                    subject: i18n::text(language, "mail.guest_invitation.subject", &values),
                    body: i18n::text(language, "mail.guest_invitation.body", &values),
                }
            })?;
            Ok(GuestInvited { link: Some(link), grant: None }.into())
        }
    }
}

/// The account an invited address already has.
struct Account {
    id: String,
    name: String,
    guest: bool,
    active: bool,
    /// The language their mail is written in.
    language: InterfaceLanguage,
}

pub fn withdraw_guest_invitation(core: &Core, principal: &Principal, input: WithdrawInvitation) -> OpResult<()> {
    let db = core.db();
    let target = grants::administered(&db, principal, &input.area_id, input.entry_id.as_deref())?;
    let removed = db.execute(
        "DELETE FROM guest_invitations WHERE id = ?1 AND node_id = ?2",
        rusqlite::params![input.invitation_id, target.node_id],
    )?;
    if removed == 0 {
        return Err(OpError::NotFound("There is no such invitation here.".into()));
    }
    Ok(().into())
}

/// Refuses the Admin Role for a Guest, on an Area and on a Subtree alike.
pub(super) fn refuse_admin(role: Role) -> Result<(), OpError> {
    if role == Role::Admin {
        return Err(OpError::InvalidInput("A Guest can hold Read or Write, never Admin.".into()));
    }
    Ok(())
}

/// The invitations of Guests to a node that have not been accepted and
/// still work, by email address.
pub(super) fn pending(db: &Connection, node_id: &str, now: i64) -> Result<Vec<GuestInvitation>, OpError> {
    let mut statement = db.prepare(
        "SELECT id, email, role, expires_at FROM guest_invitations
         WHERE node_id = ?1 AND expires_at > ?2 ORDER BY email, id",
    )?;
    let rows = statement.query_map(rusqlite::params![node_id, now], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, i64>(3)?))
    })?;
    let mut invitations = Vec::new();
    for row in rows {
        let (id, email, role, expires_at) = row?;
        let role = stored_role(&role)?;
        invitations.push(GuestInvitation { id, email, role, expires_at });
    }
    Ok(invitations)
}

/// What accepting an invitation of a Guest gives them.
pub(super) struct Accepted {
    pub(super) email: String,
    pub(super) node_id: String,
    pub(super) role: Role,
}

/// Whether an invitation still gives what it was made for: its node is still
/// in the Area it was made in and still has Grants of its own, or is the
/// Area's root, and that Area is not deleted. Holds for `invitation` joined
/// with its node as `nodes`.
const STILL_THERE: &str = "nodes.area_id = invitation.area_id
     AND (nodes.parent_id IS NULL OR nodes.own_grants)
     AND NOT EXISTS (SELECT 1 FROM deleted_areas WHERE deleted_areas.area_id = nodes.area_id)";

/// Whether a secret is that of an invitation of a Guest that has not expired
/// and has not lapsed.
pub(super) fn is_usable(db: &Connection, secret_digest: &str, now: i64) -> rusqlite::Result<bool> {
    db.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM guest_invitations AS invitation JOIN nodes ON nodes.id = invitation.node_id
              WHERE invitation.secret_digest = ?1 AND invitation.expires_at > ?2 AND {STILL_THERE})"
        ),
        rusqlite::params![secret_digest, now],
        |row| row.get(0),
    )
}

/// Whether any invitation of a Guest to this email address still works.
pub(super) fn any_usable_for(db: &Connection, email: &str, now: i64) -> rusqlite::Result<bool> {
    db.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM guest_invitations AS invitation JOIN nodes ON nodes.id = invitation.node_id
              WHERE invitation.email = ?1 AND invitation.expires_at > ?2 AND {STILL_THERE})"
        ),
        rusqlite::params![email, now],
        |row| row.get(0),
    )
}

/// Removes the invitation with this secret, which nobody will hold.
pub(super) fn discard(db: &Connection, secret_digest: &str) -> rusqlite::Result<()> {
    db.execute("DELETE FROM guest_invitations WHERE secret_digest = ?1", [secret_digest])?;
    Ok(())
}

/// Uses up the invitation of a Guest whose secret has this digest. `None`
/// when there is none that works: it expired, was withdrawn, or lapsed
/// because its Subtree left its Area or lost its own Grants, or its Area
/// was deleted.
pub(super) fn take_invitation(db: &Connection, secret_digest: &str, now: i64) -> Result<Option<Accepted>, OpError> {
    let found: Option<(String, String, String, bool)> = db
        .query_row(
            &format!(
                "SELECT invitation.email, invitation.node_id, invitation.role, {STILL_THERE}
                 FROM guest_invitations AS invitation JOIN nodes ON nodes.id = invitation.node_id
                 WHERE invitation.secret_digest = ?1 AND invitation.expires_at > ?2"
            ),
            rusqlite::params![secret_digest, now],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    discard(db, secret_digest)?;
    let Some((email, node_id, role, still_there)) = found else { return Ok(None) };
    if !still_there {
        return Ok(None);
    }
    let role = stored_role(&role)?;
    Ok(Some(Accepted { email, node_id, role }))
}

/// Gives someone who just joined with this email address the Grants of the
/// other invitations of Guests to it that still work, and removes them all,
/// so accepting one does not leave the others' Grants behind.
pub(super) fn grant_the_others(db: &Connection, email: &str, member_id: &str, now: i64) -> Result<(), OpError> {
    let mut statement = db.prepare(&format!(
        "SELECT invitation.node_id, invitation.role
         FROM guest_invitations AS invitation JOIN nodes ON nodes.id = invitation.node_id
         WHERE invitation.email = ?1 AND invitation.expires_at > ?2 AND {STILL_THERE}"
    ))?;
    let rows = statement.query_map(rusqlite::params![email, now], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let holder = Holder::Member(member_id.to_string());
    for row in rows {
        let (node_id, role) = row?;
        permissions::grant(db, &node_id, &holder, stored_role(&role)?)?;
    }
    db.execute("DELETE FROM guest_invitations WHERE email = ?1", [email])?;
    Ok(())
}

fn stored_role(stored: &str) -> Result<Role, OpError> {
    Ok(Role::from_stored(stored).ok_or_else(|| anyhow::anyhow!("an invitation has the Role {stored}"))?)
}

/// What a Role lets a Guest do, for the mail they get.
fn can(language: InterfaceLanguage, role: Role) -> String {
    match role {
        Role::Read => i18n::text(language, "mail.can.read", &[]),
        Role::Write | Role::Admin => i18n::text(language, "mail.can.write", &[]),
    }
}

/// The language a Member chose, for the mail they make Turtle send to
/// someone without an account; English for an Agent, and for a Member who
/// follows their browser.
fn language_of(db: &Connection, principal: &Principal) -> Result<InterfaceLanguage, OpError> {
    Ok(match principal {
        Principal::Member { id, .. } => super::accounts::chosen_language(db, id)?.unwrap_or(InterfaceLanguage::En),
        _ => InterfaceLanguage::En,
    })
}

/// The name of whoever invites, as their mail says it.
fn name_of(db: &Connection, principal: &Principal) -> Result<String, OpError> {
    let (table, id) = match principal {
        Principal::Member { id, .. } => ("members", id),
        Principal::Agent { id, .. } => ("agents", id),
        Principal::Anonymous | Principal::PublicReader | Principal::ShareReader { .. } | Principal::Operator => return Err(OpError::NotPermitted("Sign in first.".into())),
    };
    Ok(db.query_row(&format!("SELECT name FROM {table} WHERE id = ?1"), [id], |row| row.get(0))?)
}

/// Where a Guest is invited or given a Role: an Area, or a Page or Folder in it.
struct Place {
    area: String,
    /// The title of the Page or Folder; None for the Area itself.
    title: Option<String>,
}

fn place_of(db: &Connection, target: &Target) -> Result<Place, OpError> {
    let title = match target.entry {
        true => Some(db.query_row("SELECT title FROM nodes WHERE id = ?1", [&target.node_id], |row| row.get(0))?),
        false => None,
    };
    Ok(Place { area: target.area.name.clone(), title })
}

/// The place as a mail names it.
fn in_words(language: InterfaceLanguage, place: &Place) -> String {
    match &place.title {
        None => i18n::text(language, "mail.place.area", &[("area", &place.area)]),
        Some(title) => i18n::text(language, "mail.place.entry", &[("title", title), ("area", &place.area)]),
    }
}

/// Mails a Guest who already has an account that they were given a Role,
/// when Turtle sends mail. The Grant holds whether the mail goes out or not.
fn tell_guest(core: &Core, email: &str, language: InterfaceLanguage, inviter: &str, place: &Place, role: Role) {
    let Some(mailer) = core.mailer() else { return };
    let sign_in = match members::full_address(core, "/") {
        Ok(address) => address,
        Err(error) => {
            eprintln!("telling a Guest about a new Grant failed: {error:?}");
            return;
        }
    };
    let (place, can) = (in_words(language, place), can(language, role));
    let values = [("inviter", inviter), ("place", place.as_str()), ("can", can.as_str()), ("sign_in", sign_in.as_str())];
    let mail = Mail {
        to: email.to_string(),
        subject: i18n::text(language, "mail.guest_grant.subject", &values),
        body: i18n::text(language, "mail.guest_grant.body", &values),
    };
    if let Err(error) = mailer.send(&mail) {
        eprintln!("telling a Guest about a new Grant failed: {error:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::accounts::{get_session, principal_for_session, Nothing};
    use crate::ops::areas::{create_area, list_areas, NewArea};
    use crate::ops::members::{accept_invitation, Joining};
    use crate::ops::permissions::Role;
    use crate::mail::fake::FakeMailer;
    use crate::ops::accounts::{sign_in, Credentials};
    use crate::ops::areas::AreaId;
    use crate::ops::grants::{
        break_inheritance, list_grants, remove_grant, restore_inheritance, set_grant, GrantsOfArea, InheritanceOf,
        RemoveGrant, SetGrant,
    };
    use crate::ops::moves::{move_entry, MoveEntry, Place};
    use crate::ops::members::{
        deactivate_member, list_members, make_member, set_workspace_admin, MemberId, SetWorkspaceAdmin,
    };
    use crate::ops::testing::{fresh, fresh_with_mail, give_role, guest, member};
    use crate::ops::tokens::{create_token, principal_for_token, NewToken};
    use crate::ops::trash::{delete_area, restore_area};
    use crate::ops::tree::{create_folder, get_tree, NewEntry, TreeOfArea};
    use crate::ops::{Core, Principal, Reply, SessionChange};

    fn area(core: &Core, admin: &Principal, name: &str) -> String {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output.id
    }

    fn invite(area_id: &str, email: &str, role: Role) -> GuestInvite {
        GuestInvite { area_id: area_id.into(), entry_id: None, email: email.into(), role }
    }

    fn secret_of(invited: &GuestInvited) -> String {
        let link = invited.link.as_ref().expect("a new Guest gets a link");
        link.address.as_deref().expect("the link was returned").rsplit('/').next().unwrap().to_string()
    }

    fn accept(core: &Core, secret: &str) -> Result<Reply<crate::ops::accounts::Member>, crate::ops::OpError> {
        accept_invitation(
            core,
            &Principal::Anonymous,
            None,
            Joining { secret: secret.into(), name: "Gus".into(), password: "a long enough password".into() },
        )
    }

    fn signed_in<T>(core: &Core, reply: &Reply<T>) -> Principal {
        let SessionChange::Start(secret) = &reply.session else { panic!("no session was started") };
        principal_for_session(core, secret).unwrap()
    }

    #[test]
    fn an_invited_guest_reaches_exactly_the_area_with_the_role_and_has_no_personal_area() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        area(&core, &grace, "Sales");

        let invited = invite_guest(&core, &grace, invite(&area_id, "gus@example.org", Role::Write)).unwrap().output;
        assert_eq!(invited.grant, None);
        let joined = accept(&core, &secret_of(&invited)).unwrap();
        assert!(joined.output.guest);
        let gus = signed_in(&core, &joined);

        let areas = list_areas(&core, &gus, Nothing {}).unwrap().output.areas;
        let seen: Vec<_> = areas.iter().map(|area| (area.name.as_str(), area.role, area.personal)).collect();
        assert_eq!(seen, [("Engineering", Role::Write, false)]);
        assert!(get_session(&core, &gus, Nothing {}).unwrap().output.member.unwrap().guest);
    }

    /// A Folder "Handbook" in the Area, with its own Grants, where Lin is
    /// Admin and Ken has Write.
    fn handbook(core: &Core, grace: &Principal, area_id: &str, lin: &Principal, ken: &Principal) -> String {
        let at = NewEntry { area_id: area_id.into(), parent_id: None, title: "Handbook".into() };
        let handbook = create_folder(core, grace, at).unwrap().output.id;
        break_inheritance(core, grace, InheritanceOf { entry_id: handbook.clone() }).unwrap();
        for (who, role) in [(lin, Role::Admin), (ken, Role::Write)] {
            let holder = GrantHolder::Member { member_id: id_of(who) };
            let grant = SetGrant { area_id: area_id.into(), entry_id: Some(handbook.clone()), holder, role };
            set_grant(core, grace, grant).unwrap();
        }
        handbook
    }

    fn id_of(principal: &Principal) -> String {
        let Principal::Member { id, .. } = principal else { panic!("not a Member") };
        id.clone()
    }

    #[test]
    fn an_admin_of_a_subtree_invites_a_guest_to_it_and_someone_with_write_there_cannot() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let lin = member(&core, "Lin", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace, "Engineering");
        let handbook = handbook(&core, &grace, &area_id, &lin, &ken);
        let to_handbook = |email: &str| GuestInvite { entry_id: Some(handbook.clone()), ..invite(&area_id, email, Role::Read) };

        let refused = invite_guest(&core, &ken, to_handbook("gus@example.org")).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        let invited = invite_guest(&core, &lin, to_handbook("gus@example.org")).unwrap().output;
        let gus = signed_in(&core, &accept(&core, &secret_of(&invited)).unwrap());

        let areas = list_areas(&core, &gus, Nothing {}).unwrap().output.areas;
        assert_eq!(areas.len(), 1);
        assert!(areas[0].partial, "the Guest reaches only the Subtree");
        let tree = get_tree(&core, &gus, TreeOfArea { area_id: area_id.clone() }).unwrap().output;
        let shown: Vec<_> = tree.entries.iter().map(|entry| (entry.title.as_str(), entry.role)).collect();
        assert_eq!(shown, [("Handbook", Role::Read)]);
    }

    #[test]
    fn a_guest_is_never_invited_as_admin() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let refused = invite_guest(&core, &grace, invite(&area_id, "gus@example.org", Role::Admin)).unwrap_err();
        assert_eq!(refused.kind(), "invalid_input");
    }

    #[test]
    fn a_members_address_is_refused_and_a_guests_gets_the_grant_without_a_second_account() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let sales = area(&core, &grace, "Sales");

        let refused = invite_guest(&core, &grace, invite(&engineering, "member-grace@example.org", Role::Read)).unwrap_err();
        assert_eq!(refused.kind(), "conflict");
        assert!(refused.message().contains("Give them a Grant"), "{}", refused.message());

        invite_guest(&core, &grace, invite(&engineering, "gus@example.org", Role::Write)).unwrap();
        let mailed = mailer.sent().pop().unwrap();
        let secret = mailed.body.split_whitespace().find(|word| word.contains("/join/")).unwrap().rsplit('/').next().unwrap().to_string();
        let gus = signed_in(&core, &accept(&core, &secret).unwrap());

        let again = invite_guest(&core, &grace, invite(&sales, "Gus@Example.org", Role::Read)).unwrap().output;
        assert_eq!(again.link, None);
        let grant = again.grant.expect("the Guest got the Grant at once");
        assert_eq!((grant.name.as_str(), grant.role, grant.guest), ("Gus", Role::Read, true));
        let told = mailer.sent().pop().unwrap();
        assert_eq!(told.to, "gus@example.org");
        assert!(told.subject.contains("Sales"), "{}", told.subject);

        let areas = list_areas(&core, &gus, Nothing {}).unwrap().output.areas;
        let seen: Vec<_> = areas.iter().map(|area| (area.name.as_str(), area.role)).collect();
        assert_eq!(seen, [("Engineering", Role::Write), ("Sales", Role::Read)]);
        let ada = member(&core, "Ada", true);
        let accounts = list_members(&core, &ada, Nothing {}).unwrap().output.members;
        assert_eq!(accounts.iter().filter(|entry| entry.email == "gus@example.org").count(), 1);
    }

    #[test]
    fn a_new_guest_is_invited_in_the_inviter_s_language_and_a_guest_is_told_of_a_grant_in_their_own() {
        let (core, mailer) = fresh_with_mail(FakeMailer::default());
        let grace = member(&core, "Grace", false);
        let german = crate::ops::accounts::LanguageChoice { language: Some(InterfaceLanguage::De) };
        crate::ops::accounts::set_language(&core, &grace, german).unwrap();
        let engineering = area(&core, &grace, "Engineering");
        let sales = area(&core, &grace, "Sales");
        let support = area(&core, &grace, "Support");

        invite_guest(&core, &grace, invite(&engineering, "gus@example.org", Role::Write)).unwrap();
        let mailed = mailer.sent().pop().unwrap();
        assert_eq!(mailed.subject, "Grace lädt Sie auf Turtle ein: Bereich Engineering");
        assert!(
            mailed.body.starts_with("Grace lädt Sie als Gast auf Turtle ein, wo Sie lesen und schreiben können: Bereich Engineering.\n"),
            "{}",
            mailed.body
        );
        let secret = mailed.body.split_whitespace().find(|word| word.contains("/join/")).unwrap().rsplit('/').next().unwrap().to_string();
        let gus = signed_in(&core, &accept(&core, &secret).unwrap());

        // Gus follows the browser, so is written to in English, whoever gives the Grant.
        invite_guest(&core, &grace, invite(&sales, "gus@example.org", Role::Read)).unwrap();
        let told = mailer.sent().pop().unwrap();
        assert_eq!(told.subject, "Grace gave you access to the Area Sales on Turtle");
        assert_eq!(
            told.body,
            "Grace gave you access to the Area Sales on Turtle, where you can now read.\n\nSign in here:\nhttps://turtle.example.org/\n"
        );

        let german = crate::ops::accounts::LanguageChoice { language: Some(InterfaceLanguage::De) };
        crate::ops::accounts::set_language(&core, &gus, german).unwrap();
        invite_guest(&core, &grace, invite(&support, "gus@example.org", Role::Read)).unwrap();
        assert_eq!(mailer.sent().pop().unwrap().subject, "Grace hat Ihnen auf Turtle Zugriff gegeben: Bereich Support");
    }

    fn listed(core: &Core, admin: &Principal, area_id: &str, entry_id: Option<&str>) -> Vec<GuestInvitation> {
        let grants = GrantsOfArea { area_id: area_id.into(), entry_id: entry_id.map(Into::into) };
        list_grants(core, admin, grants).unwrap().output.invitations
    }

    #[test]
    fn a_pending_invitation_is_listed_with_the_grants_until_it_is_withdrawn_and_then_its_link_fails() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let invited = invite_guest(&core, &grace, invite(&area_id, "gus@example.org", Role::Write)).unwrap().output;

        let pending = listed(&core, &grace, &area_id, None);
        let shown: Vec<_> = pending.iter().map(|invitation| (invitation.email.as_str(), invitation.role)).collect();
        assert_eq!(shown, [("gus@example.org", Role::Write)]);

        let withdraw = WithdrawInvitation { area_id: area_id.clone(), entry_id: None, invitation_id: pending[0].id.clone() };
        withdraw_guest_invitation(&core, &grace, withdraw).unwrap();
        assert_eq!(listed(&core, &grace, &area_id, None), []);
        assert_eq!(accept(&core, &secret_of(&invited)).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn an_accepted_invitation_is_no_longer_listed() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let invited = invite_guest(&core, &grace, invite(&area_id, "gus@example.org", Role::Read)).unwrap().output;
        accept(&core, &secret_of(&invited)).unwrap();
        assert_eq!(listed(&core, &grace, &area_id, None), []);
    }

    #[test]
    fn an_invitation_expires_after_as_long_as_a_members() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let invited = invite_guest(&core, &grace, invite(&area_id, "gus@example.org", Role::Read)).unwrap().output;
        assert_eq!(invited.link.as_ref().unwrap().expires_at, core.now() + 7 * 24 * 60 * 60);
        core.advance(7 * 24 * 60 * 60);
        assert_eq!(listed(&core, &grace, &area_id, None), []);
        assert_eq!(accept(&core, &secret_of(&invited)).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn an_invitation_to_a_subtree_lapses_when_it_moves_to_another_area_or_inherits_again() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let lin = member(&core, "Lin", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace, "Engineering");
        let sales = area(&core, &grace, "Sales");
        let handbook = handbook(&core, &grace, &area_id, &lin, &ken);
        let to_handbook = |email: &str| GuestInvite { entry_id: Some(handbook.clone()), ..invite(&area_id, email, Role::Read) };
        let moved_away = invite_guest(&core, &grace, to_handbook("gus@example.org")).unwrap().output;

        let away = MoveEntry { id: handbook.clone(), to: Place { area_id: sales.clone(), parent_id: None, before_id: None } };
        move_entry(&core, &grace, away).unwrap();
        assert_eq!(accept(&core, &secret_of(&moved_away)).unwrap_err().kind(), "not_permitted");

        let back = MoveEntry { id: handbook.clone(), to: Place { area_id: area_id.clone(), parent_id: None, before_id: None } };
        move_entry(&core, &grace, back).unwrap();
        break_inheritance(&core, &grace, InheritanceOf { entry_id: handbook.clone() }).unwrap();
        let inherits_again = invite_guest(&core, &grace, to_handbook("ines@example.org")).unwrap().output;
        restore_inheritance(&core, &grace, InheritanceOf { entry_id: handbook.clone() }).unwrap();
        assert_eq!(accept(&core, &secret_of(&inherits_again)).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn an_invitation_lapses_when_its_area_is_deleted_and_stays_lapsed_once_restored() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ada = member(&core, "Ada", true);
        let area_id = area(&core, &grace, "Engineering");
        let invited = invite_guest(&core, &grace, invite(&area_id, "gus@example.org", Role::Read)).unwrap().output;
        delete_area(&core, &grace, AreaId { id: area_id.clone() }).unwrap();
        restore_area(&core, &ada, AreaId { id: area_id.clone() }).unwrap();
        assert_eq!(accept(&core, &secret_of(&invited)).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn a_guest_with_no_grant_left_still_signs_in_and_sees_no_area() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let invited = invite_guest(&core, &grace, invite(&area_id, "gus@example.org", Role::Read)).unwrap().output;
        let gus = signed_in(&core, &accept(&core, &secret_of(&invited)).unwrap());
        let remove = RemoveGrant { area_id: area_id.clone(), entry_id: None, holder: GrantHolder::Member { member_id: id_of(&gus) } };
        remove_grant(&core, &grace, remove).unwrap();

        let credentials = Credentials { email: "gus@example.org".into(), password: "a long enough password".into() };
        let again = signed_in(&core, &sign_in(&core, &Principal::Anonymous, None, credentials).unwrap());
        assert_eq!(list_areas(&core, &again, Nothing {}).unwrap().output.areas, []);
    }

    #[test]
    fn a_guest_is_given_admin_neither_on_an_area_nor_on_a_subtree() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let lin = member(&core, "Lin", false);
        let ken = member(&core, "Ken", false);
        let gus = guest(&core, "Gus");
        let area_id = area(&core, &grace, "Engineering");
        let handbook = handbook(&core, &grace, &area_id, &lin, &ken);
        let holder = || GrantHolder::Member { member_id: id_of(&gus) };

        for entry_id in [None, Some(handbook.clone())] {
            let admin = SetGrant { area_id: area_id.clone(), entry_id: entry_id.clone(), holder: holder(), role: Role::Admin };
            assert_eq!(set_grant(&core, &grace, admin).unwrap_err().kind(), "invalid_input", "on {entry_id:?}");
            let write = SetGrant { area_id: area_id.clone(), entry_id, holder: holder(), role: Role::Write };
            set_grant(&core, &grace, write).unwrap();
        }
    }

    #[test]
    fn a_guest_cannot_create_an_area() {
        let core = fresh();
        let gus = guest(&core, "Gus");
        let refused = create_area(&core, &gus, NewArea { name: "Mine".into() }).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
    }

    #[test]
    fn a_guests_token_reaches_no_more_than_the_guest() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let gus = guest(&core, "Gus");
        let area_id = area(&core, &grace, "Engineering");
        area(&core, &grace, "Sales");
        give_role(&core, &area_id, &gus, Role::Read);

        let made = create_token(&core, &gus, NewToken { name: "Laptop".into(), read_only: false, area_ids: None, expires_at: None, agent_id: None });
        let value = made.unwrap().output.value;
        let acting = principal_for_token(&core, &value).unwrap().expect("the Token works");
        let areas = list_areas(&core, &acting, Nothing {}).unwrap().output.areas;
        let seen: Vec<_> = areas.iter().map(|area| (area.name.as_str(), area.role)).collect();
        assert_eq!(seen, [("Engineering", Role::Read)]);
        assert_eq!(create_area(&core, &acting, NewArea { name: "Mine".into() }).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn a_workspace_admin_sees_guests_marked_among_the_members_and_deactivates_them() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let gus = guest(&core, "Gus");
        let listed = list_members(&core, &ada, Nothing {}).unwrap().output.members;
        let shown: Vec<_> = listed.iter().map(|entry| (entry.name.as_str(), entry.guest)).collect();
        assert_eq!(shown, [("Ada", false), ("Gus", true)]);

        let gone = deactivate_member(&core, &ada, MemberId { id: id_of(&gus) }).unwrap().output;
        assert!(gone.guest && !gone.active);
    }

    #[test]
    fn a_guest_is_never_made_workspace_admin() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let gus = guest(&core, "Gus");
        let refused = set_workspace_admin(&core, &ada, SetWorkspaceAdmin { id: id_of(&gus), workspace_admin: true }).unwrap_err();
        assert_eq!(refused.kind(), "conflict");
    }

    #[test]
    fn a_guest_made_a_member_gets_a_personal_area_is_reached_by_grants_to_all_members_and_keeps_their_grants() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let grace = member(&core, "Grace", false);
        let gus = guest(&core, "Gus");
        let engineering = area(&core, &grace, "Engineering");
        let everyone = area(&core, &grace, "Everyone");
        give_role(&core, &engineering, &gus, Role::Write);
        let all = SetGrant { area_id: everyone.clone(), entry_id: None, holder: GrantHolder::AllMembers, role: Role::Read };
        set_grant(&core, &grace, all).unwrap();

        let made = make_member(&core, &ada, MemberId { id: id_of(&gus) }).unwrap().output;
        assert!(!made.guest);

        let areas = list_areas(&core, &gus, Nothing {}).unwrap().output.areas;
        let seen: Vec<_> = areas.iter().map(|area| (area.name.as_str(), area.role, area.personal)).collect();
        assert_eq!(
            seen,
            [("Personal", Role::Admin, true), ("Engineering", Role::Write, false), ("Everyone", Role::Read, false)]
        );
        assert!(!get_session(&core, &gus, Nothing {}).unwrap().output.member.unwrap().guest);
        assert_eq!(make_member(&core, &ada, MemberId { id: id_of(&gus) }).unwrap_err().kind(), "conflict");
    }

    #[test]
    fn only_a_workspace_admin_makes_a_guest_a_member() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let gus = guest(&core, "Gus");
        assert_eq!(make_member(&core, &grace, MemberId { id: id_of(&gus) }).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn accepting_one_invitation_also_gives_the_grants_of_the_other_invitations_to_that_address() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let sales = area(&core, &grace, "Sales");
        let first = invite_guest(&core, &grace, invite(&engineering, "gus@example.org", Role::Write)).unwrap().output;
        let second = invite_guest(&core, &grace, invite(&sales, "gus@example.org", Role::Read)).unwrap().output;

        let gus = signed_in(&core, &accept(&core, &secret_of(&first)).unwrap());
        let areas = list_areas(&core, &gus, Nothing {}).unwrap().output.areas;
        let seen: Vec<_> = areas.iter().map(|area| (area.name.as_str(), area.role)).collect();
        assert_eq!(seen, [("Engineering", Role::Write), ("Sales", Role::Read)]);
        assert_eq!(listed(&core, &grace, &sales, None), []);
        assert_eq!(accept(&core, &secret_of(&second)).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn a_guest_writes_no_quick_notes_even_where_they_may_write() {
        use crate::ops::quick_notes::{create_quick_note, NewQuickNote};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let invited = invite_guest(&core, &grace, invite(&area_id, "gus@example.org", Role::Write)).unwrap().output;
        let gus = signed_in(&core, &accept(&core, &secret_of(&invited)).unwrap());

        let note = NewQuickNote { title: "Idea".into(), markdown: None, editor_state: None, area_id: Some(area_id) };
        assert_eq!(create_quick_note(&core, &gus, note).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn a_standalone_agent_with_admin_is_not_offered_guests_to_pick() {
        use crate::ops::agents::{create_agent, NewAgent};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ada = member(&core, "Ada", true);
        let area_id = area(&core, &grace, "Engineering");
        guest(&core, "Gus");
        let reviewer = create_agent(&core, &ada, NewAgent { name: "Reviewer".into() }).unwrap().output.id;
        let holder = GrantHolder::Agent { agent_id: reviewer.clone() };
        set_grant(&core, &grace, SetGrant { area_id: area_id.clone(), entry_id: None, holder, role: Role::Admin }).unwrap();
        let robot = Principal::Agent {
            id: reviewer,
            token: crate::ops::TokenLimits { id: "t1".into(), read_only: false, areas: None },
        };

        let named = |by: &Principal| -> Vec<String> {
            let grants = GrantsOfArea { area_id: area_id.clone(), entry_id: None };
            list_grants(&core, by, grants).unwrap().output.members.into_iter().map(|member| member.name).collect()
        };
        assert!(named(&grace).contains(&"Gus".to_string()));
        assert!(!named(&robot).contains(&"Gus".to_string()));
    }

    #[test]
    fn a_guests_address_is_not_invited_as_a_member() {
        use crate::ops::members::{invite_member, Invite};
        let core = fresh();
        let ada = member(&core, "Ada", true);
        guest(&core, "Gus");
        let refused = invite_member(&core, &ada, Invite { email: "guest-gus@example.org".into() }).unwrap_err();
        assert_eq!(refused.kind(), "conflict");
        assert!(refused.message().contains("Make them a Member"), "{}", refused.message());
    }
}
