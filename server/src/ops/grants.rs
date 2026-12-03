//! Grants on an Area or a Subtree: who holds which Role there, as its Admins
//! manage it.
//!
//! Grants given on the root of an Area are inherited by the whole Area. A Page
//! or Folder that breaks Inheritance gets its own, which its Subtree inherits
//! instead. Admins of the Area stay Admin there whatever those say.

use super::areas::{self, Area};
use super::permissions::{self, Holder, Role};
use super::tree::{self, root_of};
use super::guests::{self, GuestInvitation};
use super::{Catalogue, Core, OpError, OpResult, Principal};
use rusqlite::Connection;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue
        .add(
            "list_grants",
            "Lists the Grants of an Area, or with entry_id those of a Page or Folder that has its own, the invitations of Guests there not accepted yet, and the active Members, Guests, Groups and standalone Agents a Grant can be given to. A Group's Grant names the active Members in it. The Admins of the Area are listed on a Page or Folder too, as Admin of the Area. Needs the Admin Role on the Area, or on the Page or Folder. A Personal Area has no Grants.",
            list_grants,
        )
        .changes = false;
    catalogue.add(
        "set_grant",
        "Gives a Member, a Guest, a standalone Agent, a Group, or all Members at once, a Role on an Area, or with entry_id on a Page or Folder that has its own Grants, replacing the Role they held there. A Grant to all Members does not include Guests or standalone Agents, and a Guest can hold Read or Write but never Admin. A Grant to a Group reaches the Members in it for as long as they are in it. Someone holding several Grants, by name, through Groups or as one of all Members, gets the highest Role. The last Admin of an Area who is a person keeps that Role, and a Group does not count as one, and an Admin of the Area keeps the Admin Role on every Page and Folder in it. Needs the Admin Role on the Area, or on the Page or Folder. Nobody can be given a Role on a Personal Area.",
        set_grant,
    );
    catalogue.add(
        "remove_grant",
        "Takes away the Grant of a Member, a standalone Agent, a Group, or all Members, on an Area, or with entry_id on a Page or Folder that has its own Grants. The last Admin of an Area who is a person keeps that Role, and an Admin of the Area keeps the Admin Role on every Page and Folder in it. Needs the Admin Role on the Area, or on the Page or Folder.",
        remove_grant,
    );
    catalogue.add(
        "break_inheritance",
        "Gives a Page or Folder Grants of its own, which its Subtree inherits instead of those above it. They start as a copy of the ones it inherited and then change with set_grant and remove_grant, to let in fewer or more people than the Area does. The Admins of the Area stay Admin there whatever they say. Needs the Admin Role on the Area. Not in a Personal Area.",
        break_inheritance,
    );
    catalogue.add(
        "restore_inheritance",
        "Drops the Grants of a Page or Folder of its own, so that it and its Subtree inherit the Grants above it again. Needs the Admin Role on the Area. Not in a Personal Area.",
        restore_inheritance,
    );
}

/// Who a Grant is given to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GrantHolder {
    Member { member_id: String },
    /// A standalone Agent.
    Agent { agent_id: String },
    /// Every Member of the Workspace, including those who join later, but
    /// no standalone Agent.
    AllMembers,
    /// Every Member in the Group, for as long as they are in it.
    Group { group_id: String },
}

/// One Grant on an Area, or on a Page or Folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Grant {
    pub holder: GrantHolder,
    /// The Member's, Agent's or Group's name, or "All Members".
    pub name: String,
    pub role: Role,
    /// On a Page or Folder: the holder is Admin of the Area, so holds the
    /// Admin Role here whatever its own Grants say, and cannot be removed
    /// here. Always false on an Area.
    pub area_admin: bool,
    /// The holder is a Guest.
    pub guest: bool,
    /// For a Group's Grant, the names of the active Members in it, who hold
    /// the Role through it; absent for any other Grant, and for a standalone
    /// Agent, who sees no Groups.
    pub group_members: Option<Vec<String>>,
}

/// A Member or Guest who can be given a Grant. Only the name: email
/// addresses are for Workspace Admins, and any Member can be the Admin of an
/// Area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GrantableMember {
    pub id: String,
    pub name: String,
    /// A Guest, who can be given Read or Write but never Admin.
    pub guest: bool,
}

/// A Group that can be given a Grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GrantableGroup {
    pub id: String,
    pub name: String,
    /// How many active Members are in it.
    pub member_count: u32,
}

/// A standalone Agent that can be given a Grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GrantableAgent {
    pub id: String,
    pub name: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GrantList {
    /// The Area. For the Grants of a Page or Folder, its Role is the one the
    /// caller holds on the Page or Folder.
    pub area: Area,
    /// The Page or Folder whose own Grants these are; absent for the Area's.
    pub entry_id: Option<String>,
    /// All Members first, then each Member, Group or Agent by name.
    pub grants: Vec<Grant>,
    /// Every active Member and Guest by name, to choose whom to give a Role.
    pub members: Vec<GrantableMember>,
    /// Every Group by name, likewise; none for a standalone Agent, who sees
    /// no Groups.
    pub groups: Vec<GrantableGroup>,
    /// Every active standalone Agent by name, likewise.
    pub agents: Vec<GrantableAgent>,
    /// The invitations of Guests here that have not been accepted yet and
    /// still work, by email address.
    pub invitations: Vec<GuestInvitation>,
}

/// What a change of Grants leaves the caller with.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RoleAfterwards {
    /// The Role the caller now holds on the Area, or on the Page or Folder;
    /// absent once they have none.
    pub role: Option<Role>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GrantsOfArea {
    pub area_id: String,
    /// A Page or Folder of the Area with its own Grants; the Area itself if absent.
    #[serde(default)]
    pub entry_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetGrant {
    pub area_id: String,
    /// A Page or Folder of the Area with its own Grants; the Area itself if absent.
    #[serde(default)]
    pub entry_id: Option<String>,
    pub holder: GrantHolder,
    pub role: Role,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoveGrant {
    pub area_id: String,
    /// A Page or Folder of the Area with its own Grants; the Area itself if absent.
    #[serde(default)]
    pub entry_id: Option<String>,
    pub holder: GrantHolder,
}

/// The Page or Folder whose Inheritance to break or restore.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct InheritanceOf {
    pub entry_id: String,
}

/// Where Grants are managed: the root of an Area, or a Page or Folder with
/// its own Grants.
pub(super) struct Target {
    pub(super) area: Area,
    pub(super) node_id: String,
    /// Whether it is a Page or Folder rather than the Area's root.
    pub(super) entry: bool,
}

pub fn list_grants(core: &Core, principal: &Principal, input: GrantsOfArea) -> OpResult<GrantList> {
    let db = core.db();
    let target = administered(&db, principal, &input.area_id, input.entry_id.as_deref())?;
    Ok(grant_list(&db, principal, target, core.now())?.into())
}

pub fn set_grant(core: &Core, principal: &Principal, input: SetGrant) -> OpResult<RoleAfterwards> {
    let mut db = core.db();
    let transaction = db.transaction()?;
    let target = administered(&transaction, principal, &input.area_id, input.entry_id.as_deref())?;
    let holder = holder_of(&transaction, &input.holder)?;
    if target.entry {
        stays_admin_of_area(&transaction, &target.node_id, &holder)?;
    }
    if let Holder::Member(member_id) = &holder {
        if permissions::is_guest_account(&transaction, member_id)? {
            guests::refuse_admin(input.role)?;
        }
    }
    permissions::grant(&transaction, &target.node_id, &holder, input.role)?;
    if !target.entry {
        keep_one_admin(&transaction, &target.node_id)?;
        // A new Admin of the Area is Admin on every Subtree anyway; a Grant
        // of their own there would come back to life once they step down.
        if input.role == Role::Admin {
            permissions::revoke_beneath(&transaction, &target.area.id, &holder)?;
        }
    }
    transaction.commit()?;
    core.access_changed();
    role_afterwards(&db, principal, &target.node_id)
}

pub fn remove_grant(core: &Core, principal: &Principal, input: RemoveGrant) -> OpResult<RoleAfterwards> {
    let mut db = core.db();
    let transaction = db.transaction()?;
    let target = administered(&transaction, principal, &input.area_id, input.entry_id.as_deref())?;
    // Unlike giving one, removing a deactivated Member's or Agent's Grant is fine.
    let holder = Holder::from(&input.holder);
    if target.entry {
        stays_admin_of_area(&transaction, &target.node_id, &holder)?;
    }
    if !permissions::revoke(&transaction, &target.node_id, &holder)? {
        return Err(OpError::NotFound(if target.entry {
            "There is no such Grant on this Page or Folder.".into()
        } else {
            "There is no such Grant on this Area.".into()
        }));
    }
    if !target.entry {
        keep_one_admin(&transaction, &target.node_id)?;
    }
    transaction.commit()?;
    core.access_changed();
    role_afterwards(&db, principal, &target.node_id)
}

pub fn break_inheritance(core: &Core, principal: &Principal, input: InheritanceOf) -> OpResult<GrantList> {
    let mut db = core.db();
    let transaction = db.transaction()?;
    let entry = entry_of_administered_area(&transaction, principal, &input.entry_id)?;
    if permissions::has_own_grants(&transaction, &input.entry_id)? {
        return Err(OpError::Conflict("This Page or Folder already has its own Grants.".into()));
    }
    let inherited_from = permissions::governing_node(&transaction, &input.entry_id)?
        .ok_or_else(|| anyhow::anyhow!("node {} is in no Area", input.entry_id))?;
    // The Admins of the Area are Admin there anyway, not through a copy.
    let area_admins = permissions::area_admins_of(&transaction, &input.entry_id)?;
    for (holder, role) in permissions::grants_on(&transaction, &inherited_from)? {
        if !area_admins.contains(&holder) {
            permissions::grant(&transaction, &input.entry_id, &holder, role)?;
        }
    }
    permissions::set_own_grants(&transaction, &input.entry_id, true)?;
    let pages = tree::pages_in_subtree(&transaction, &input.entry_id)?;
    transaction.commit()?;
    access_moved(core, &pages);
    let area = area_with_role(&db, principal, &entry.area_id, entry.role)?;
    Ok(grant_list(&db, principal, Target { area, node_id: input.entry_id, entry: true }, core.now())?.into())
}

pub fn restore_inheritance(core: &Core, principal: &Principal, input: InheritanceOf) -> OpResult<RoleAfterwards> {
    let mut db = core.db();
    let transaction = db.transaction()?;
    entry_of_administered_area(&transaction, principal, &input.entry_id)?;
    if !permissions::has_own_grants(&transaction, &input.entry_id)? {
        return Err(OpError::Conflict("This Page or Folder already inherits the Grants above it.".into()));
    }
    permissions::set_own_grants(&transaction, &input.entry_id, false)?;
    let pages = tree::pages_in_subtree(&transaction, &input.entry_id)?;
    transaction.commit()?;
    access_moved(core, &pages);
    role_afterwards(&db, principal, &input.entry_id)
}

/// Tells search that other Grants govern these Pages now, and open editors
/// to check their access again.
fn access_moved(core: &Core, pages: &[String]) {
    for page in pages {
        core.page_changed(page);
    }
    core.access_changed();
}

/// A Page or Folder in an Area the principal is Admin of, outside a Personal
/// Area, for breaking or restoring its Inheritance.
fn entry_of_administered_area(db: &Connection, principal: &Principal, node_id: &str) -> Result<tree::ReadableEntry, OpError> {
    areas::signed_in(principal)?;
    let entry = tree::readable_entry(db, principal, node_id, None)?;
    // A Subtree's own Admin who cannot read the Area is refused like any
    // other: the Entry they asked about is one they can read.
    let refusal = "Only an Admin of the Area can break or restore the Inheritance of its Pages and Folders.";
    match areas::administered_area(db, principal, &entry.area_id, refusal) {
        Err(OpError::NotFound(_)) => Err(OpError::NotPermitted(refusal.into())),
        Err(error) => Err(error),
        Ok(_) => Ok(entry),
    }
}

/// Refuses to give or take a Grant on a Page or Folder from an Admin of the
/// Area, who is Admin there whatever its own Grants say.
fn stays_admin_of_area(db: &Connection, node_id: &str, holder: &Holder) -> Result<(), OpError> {
    if permissions::area_admins_of(db, node_id)?.contains(holder) {
        return Err(OpError::Conflict(
            "An Admin of the Area keeps the Admin Role on every Page and Folder in it. Change their Role on the Area instead.".into(),
        ));
    }
    Ok(())
}

/// Refuses a change that would leave an Area without an Admin who can act:
/// all Members, or a Member who is not deactivated. Workspace Admins do not
/// count, since they reach every Area without a Grant, and neither do
/// standalone Agents: a person has to stay able to manage the Area. Nor do
/// Groups, which can become empty at any time without a Grant changing. A
/// Subtree needs no such rule, since the Admins of its Area are Admin there.
fn keep_one_admin(db: &Connection, root_id: &str) -> Result<(), OpError> {
    let any_admin: bool = db.query_row(
        "SELECT EXISTS (
             SELECT 1 FROM grants
             WHERE node_id = ?1 AND role = 'admin'
               AND (holder = 'all_members'
                    OR holder IN (SELECT 'member:' || id FROM members WHERE deactivated_at IS NULL))
         )",
        [root_id],
        |row| row.get(0),
    )?;
    if !any_admin {
        return Err(OpError::Conflict(
            "An Area needs at least one Admin. Make someone else Admin first.".into(),
        ));
    }
    Ok(())
}

fn role_afterwards(db: &Connection, principal: &Principal, node_id: &str) -> OpResult<RoleAfterwards> {
    let role = permissions::role_on(db, principal, node_id)?;
    Ok(RoleAfterwards { role }.into())
}

/// Where the principal manages Grants: the Area, which they are Admin of, or
/// a Page or Folder in it with its own Grants, which they are Admin of.
pub(super) fn administered(db: &Connection, principal: &Principal, area_id: &str, node_id: Option<&str>) -> Result<Target, OpError> {
    areas::signed_in(principal)?;
    let Some(node_id) = node_id else {
        let area = areas::administered_area(db, principal, area_id, "Only an Admin of this Area can manage who has access to it.")?;
        let node_id = root_of(db, &area.id)?;
        return Ok(Target { area, node_id, entry: false });
    };
    let entry = tree::readable_entry(db, principal, node_id, None)?;
    if entry.area_id != area_id {
        return Err(OpError::NotFound("There is no such Page or Folder in this Area.".into()));
    }
    if entry.role < Role::Admin {
        return Err(OpError::NotPermitted(
            "Only an Admin of this Page or Folder can manage who has access to it.".into(),
        ));
    }
    if permissions::personal_member_of(db, node_id)?.is_some() {
        return Err(areas::personal_area_refused());
    }
    if !permissions::has_own_grants(db, node_id)? {
        return Err(OpError::Conflict(
            "This Page or Folder takes its Grants from above it. Break its Inheritance first to give it Grants of its own.".into(),
        ));
    }
    let area = area_with_role(db, principal, area_id, entry.role)?;
    Ok(Target { area, node_id: node_id.to_string(), entry: true })
}

/// The Area a Page or Folder is in, with the Role the caller holds on the
/// Page or Folder.
fn area_with_role(db: &Connection, principal: &Principal, area_id: &str, role: Role) -> Result<Area, OpError> {
    Ok(Area { role, ..areas::readable_area(db, principal, area_id)? })
}

impl From<&GrantHolder> for Holder {
    fn from(holder: &GrantHolder) -> Holder {
        match holder {
            GrantHolder::AllMembers => Holder::AllMembers,
            GrantHolder::Member { member_id } => Holder::Member(member_id.clone()),
            GrantHolder::Agent { agent_id } => Holder::Agent(agent_id.clone()),
            GrantHolder::Group { group_id } => Holder::Group(group_id.clone()),
        }
    }
}

/// The holder to store, once a Member or Agent given by ID is known to be
/// active, or a Group to exist.
fn holder_of(db: &Connection, holder: &GrantHolder) -> Result<Holder, OpError> {
    let (table, id, missing) = match holder {
        GrantHolder::AllMembers => return Ok(holder.into()),
        GrantHolder::Group { group_id } => {
            super::groups::existing(db, group_id)?;
            return Ok(holder.into());
        }
        GrantHolder::Member { member_id } => ("members", member_id, "There is no such Member."),
        GrantHolder::Agent { agent_id } => ("agents", agent_id, "There is no such Agent."),
    };
    let active: bool = db.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1 AND deactivated_at IS NULL)"),
        [id],
        |row| row.get(0),
    )?;
    if !active {
        return Err(OpError::NotFound(missing.into()));
    }
    Ok(holder.into())
}

/// The Grants on a node and whom they could go to. A standalone Agent is not
/// offered Guests to pick, since it may not see who they are: it invites a
/// Guest by email address instead. Nor is it offered Groups or told who is
/// in one, since it sees no Groups.
fn grant_list(db: &Connection, principal: &Principal, target: Target, now: i64) -> Result<GrantList, OpError> {
    let Target { area, node_id, entry } = target;
    let sees_groups = super::groups::sees_groups(db, principal)?;
    let mut grants = grants_named(db, &node_id, entry)?;
    if !sees_groups {
        for grant in &mut grants {
            grant.group_members = None;
        }
    }
    let groups = if sees_groups { super::groups::grantable(db)? } else { Vec::new() };
    let offers_guests = !matches!(principal, Principal::Agent { .. });
    let mut statement = db.prepare(
        "SELECT id, name, guest FROM members WHERE deactivated_at IS NULL AND (NOT guest OR ?1)
         ORDER BY name COLLATE NOCASE, id",
    )?;
    let members = statement
        .query_map([offers_guests], |row| Ok(GrantableMember { id: row.get(0)?, name: row.get(1)?, guest: row.get(2)? }))?
        .collect::<Result<_, _>>()?;
    let mut statement = db.prepare(
        "SELECT id, name FROM agents WHERE deactivated_at IS NULL ORDER BY name COLLATE NOCASE, id",
    )?;
    let agents = statement
        .query_map([], |row| Ok(GrantableAgent { id: row.get(0)?, name: row.get(1)? }))?
        .collect::<Result<_, _>>()?;
    let invitations = guests::pending(db, &node_id, now)?;
    Ok(GrantList { area, entry_id: entry.then_some(node_id), grants, members, groups, agents, invitations })
}

/// The names of whoever holds a Grant that lets them read a Page or Folder:
/// where it takes its Grants from, with the Admins of the Area. A
/// deactivated Member or Agent reads nothing, so is left out, and so is a
/// Group with no active Member in it. A Group is named as one to a principal
/// who sees Groups; to anyone else its active Members are named instead, so
/// a Guest or standalone Agent who moves something learns no Group.
pub(super) fn readers_of(db: &Connection, principal: &Principal, node_id: &str) -> Result<Vec<String>, OpError> {
    let governing = permissions::governing_node(db, node_id)?.ok_or_else(|| anyhow::anyhow!("node {node_id} is in no Area"))?;
    let entry = permissions::has_own_grants(db, &governing)?;
    let sees_groups = super::groups::sees_groups(db, principal)?;
    let mut readers = Vec::new();
    for grant in grants_named(db, &governing, entry)? {
        if holder_of(db, &grant.holder).is_err() {
            continue;
        }
        match grant.group_members {
            Some(members) if members.is_empty() => {}
            Some(_) if sees_groups => readers.push(format!("{} (Group)", grant.name)),
            Some(members) => readers.extend(members),
            None => readers.push(grant.name),
        }
    }
    let mut seen = std::collections::HashSet::new();
    readers.retain(|name| seen.insert(name.clone()));
    Ok(readers)
}

/// The Grants on the root of an Area, or on a Page or Folder (`entry`) with
/// the Admins of its Area first among them, all Members first, then by name.
fn grants_named(db: &Connection, node_id: &str, entry: bool) -> Result<Vec<Grant>, OpError> {
    let area_admins = if entry { permissions::area_admins_of(db, node_id)? } else { Vec::new() };
    let mut held: Vec<(Holder, Role, bool)> = area_admins.iter().map(|holder| (holder.clone(), Role::Admin, true)).collect();
    for (holder, role) in permissions::grants_on(db, node_id)? {
        if !area_admins.contains(&holder) {
            held.push((holder, role, false));
        }
    }
    let mut grants = Vec::new();
    for (holder, role, area_admin) in held {
        let mut group_members = None;
        let (holder, name, guest) = match holder {
            Holder::AllMembers => (GrantHolder::AllMembers, "All Members".into(), false),
            Holder::Group(group_id) => {
                let (name, members) = super::groups::name_and_active_members(db, &group_id)?;
                group_members = Some(members);
                (GrantHolder::Group { group_id }, name, false)
            }
            Holder::Member(member_id) => {
                let (name, guest) = db.query_row("SELECT name, guest FROM members WHERE id = ?1", [&member_id], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })?;
                (GrantHolder::Member { member_id }, name, guest)
            }
            Holder::Agent(agent_id) => {
                let name = db.query_row("SELECT name FROM agents WHERE id = ?1", [&agent_id], |row| row.get(0))?;
                (GrantHolder::Agent { agent_id }, name, false)
            }
        };
        grants.push(Grant { holder, name, role, area_admin, guest, group_members });
    }
    grants.sort_by(|a, b| {
        let all_members_first = |grant: &Grant| grant.holder != GrantHolder::AllMembers;
        (all_members_first(a), a.name.to_lowercase()).cmp(&(all_members_first(b), b.name.to_lowercase()))
    });
    Ok(grants)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::testing::{fresh, member};

    fn member_id(principal: &Principal) -> String {
        let Principal::Member { id, .. } = principal else { panic!("not a Member") };
        id.clone()
    }

    fn holder(principal: &Principal) -> GrantHolder {
        GrantHolder::Member { member_id: member_id(principal) }
    }

    fn area(core: &Core, admin: &Principal) -> String {
        create_area(core, admin, NewArea { name: "Engineering".into() }).unwrap().output.id
    }

    #[test]
    fn an_area_admin_gives_a_member_a_role_and_sees_it_in_the_list() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);

        let holder = holder(&ken);
        set_grant(&core, &grace, SetGrant { area_id: area_id.clone(), entry_id: None, holder, role: Role::Write }).unwrap();

        let list = list_grants(&core, &grace, GrantsOfArea { area_id, entry_id: None }).unwrap().output;
        let shown: Vec<_> = list.grants.iter().map(|grant| (grant.name.as_str(), grant.role)).collect();
        assert_eq!(shown, [("Grace", Role::Admin), ("Ken", Role::Write)]);
    }

    fn to(area_id: &str, holder: GrantHolder, role: Role) -> SetGrant {
        SetGrant { area_id: area_id.into(), entry_id: None, holder, role }
    }

    fn shown(core: &Core, admin: &Principal, area_id: &str) -> Vec<(String, Role)> {
        let list = list_grants(core, admin, GrantsOfArea { area_id: area_id.into(), entry_id: None }).unwrap().output;
        list.grants.into_iter().map(|grant| (grant.name, grant.role)).collect()
    }

    #[test]
    fn grants_for_a_member_and_for_all_members_are_changed_and_removed() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        let ken_holder = holder(&ken);
        set_grant(&core, &grace, to(&area_id, ken_holder.clone(), Role::Read)).unwrap();
        set_grant(&core, &grace, to(&area_id, GrantHolder::AllMembers, Role::Read)).unwrap();

        set_grant(&core, &grace, to(&area_id, ken_holder.clone(), Role::Admin)).unwrap();
        assert_eq!(
            shown(&core, &grace, &area_id),
            [("All Members".into(), Role::Read), ("Grace".into(), Role::Admin), ("Ken".into(), Role::Admin)]
        );

        let removal = RemoveGrant { area_id: area_id.clone(), entry_id: None, holder: GrantHolder::AllMembers };
        remove_grant(&core, &grace, removal).unwrap();
        let removal = RemoveGrant { area_id: area_id.clone(), entry_id: None, holder: ken_holder };
        let afterwards = remove_grant(&core, &grace, removal).unwrap().output;
        assert_eq!(afterwards.role, Some(Role::Admin));
        assert_eq!(shown(&core, &grace, &area_id), [("Grace".into(), Role::Admin)]);
    }

    #[test]
    fn the_last_admin_of_an_area_can_be_neither_removed_nor_downgraded() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace);
        let grace_holder = holder(&grace);

        let downgraded = set_grant(&core, &grace, to(&area_id, grace_holder.clone(), Role::Write)).unwrap_err();
        let removal = RemoveGrant { area_id: area_id.clone(), entry_id: None, holder: grace_holder };
        let removed = remove_grant(&core, &grace, removal).unwrap_err();

        assert_eq!(downgraded.kind(), "conflict");
        assert_eq!(removed.kind(), "conflict");
        assert_eq!(shown(&core, &grace, &area_id), [("Grace".into(), Role::Admin)]);
    }

    #[test]
    fn an_admin_steps_down_once_someone_else_is_admin_and_then_holds_the_lower_role() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        let ken_holder = holder(&ken);
        set_grant(&core, &grace, to(&area_id, ken_holder, Role::Admin)).unwrap();

        let grace_holder = holder(&grace);
        let afterwards = set_grant(&core, &grace, to(&area_id, grace_holder, Role::Write)).unwrap().output;

        assert_eq!(afterwards.role, Some(Role::Write));
        assert_eq!(list_grants(&core, &grace, GrantsOfArea { area_id: area_id.clone(), entry_id: None }).unwrap_err().kind(), "not_permitted");
        assert_eq!(shown(&core, &ken, &area_id), [("Grace".into(), Role::Write), ("Ken".into(), Role::Admin)]);
    }

    #[test]
    fn an_admin_grant_for_all_members_counts_and_one_of_a_deactivated_member_does_not() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let gone = member(&core, "Gone", false);
        let area_id = area(&core, &grace);
        let gone_holder = holder(&gone);
        set_grant(&core, &grace, to(&area_id, gone_holder, Role::Admin)).unwrap();
        core.db().execute("UPDATE members SET deactivated_at = 1 WHERE id = ?1", [member_id(&gone)]).unwrap();
        let grace_holder = holder(&grace);

        let refused = set_grant(&core, &grace, to(&area_id, grace_holder.clone(), Role::Read)).unwrap_err();
        assert_eq!(refused.kind(), "conflict");

        set_grant(&core, &grace, to(&area_id, GrantHolder::AllMembers, Role::Admin)).unwrap();
        let removal = RemoveGrant { area_id: area_id.clone(), entry_id: None, holder: grace_holder };
        remove_grant(&core, &grace, removal).unwrap();
    }

    fn agent(core: &Core, name: &str) -> String {
        let ada = member(core, "Ada", true);
        let input = crate::ops::agents::NewAgent { name: name.into() };
        crate::ops::agents::create_agent(core, &ada, input).unwrap().output.id
    }

    #[test]
    fn an_area_admin_gives_a_standalone_agent_a_role_like_a_member() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let reviewer = agent(&core, "Reviewer");
        let area_id = area(&core, &grace);

        let choices = list_grants(&core, &grace, GrantsOfArea { area_id: area_id.clone(), entry_id: None }).unwrap().output;
        assert_eq!(choices.agents, [GrantableAgent { id: reviewer.clone(), name: "Reviewer".into() }]);
        let holder = GrantHolder::Agent { agent_id: reviewer.clone() };
        set_grant(&core, &grace, to(&area_id, holder.clone(), Role::Write)).unwrap();

        let list = list_grants(&core, &grace, GrantsOfArea { area_id: area_id.clone(), entry_id: None }).unwrap().output;
        let reviewer_grant = list.grants.iter().find(|grant| grant.holder == holder).unwrap();
        assert_eq!((reviewer_grant.name.as_str(), reviewer_grant.role), ("Reviewer", Role::Write));
        remove_grant(&core, &grace, RemoveGrant { area_id: area_id.clone(), entry_id: None, holder }).unwrap();
        assert_eq!(shown(&core, &grace, &area_id), [("Grace".into(), Role::Admin)]);
    }

    #[test]
    fn a_standalone_agent_does_not_count_as_the_admin_a_person_needs_and_a_deactivated_one_gets_no_grant() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let reviewer = agent(&core, "Reviewer");
        let area_id = area(&core, &grace);
        let reviewer_holder = GrantHolder::Agent { agent_id: reviewer.clone() };
        set_grant(&core, &grace, to(&area_id, reviewer_holder, Role::Admin)).unwrap();

        let stepping_down = set_grant(&core, &grace, to(&area_id, holder(&grace), Role::Write)).unwrap_err();
        assert_eq!(stepping_down.kind(), "conflict");

        let barbara = member(&core, "Barbara", true);
        crate::ops::agents::deactivate_agent(&core, &barbara, crate::ops::agents::AgentId { id: reviewer.clone() }).unwrap();
        let other = area(&core, &grace);
        let refused = set_grant(&core, &grace, to(&other, GrantHolder::Agent { agent_id: reviewer }, Role::Read)).unwrap_err();
        assert_eq!(refused.kind(), "not_found");
        let list = list_grants(&core, &grace, GrantsOfArea { area_id: other, entry_id: None }).unwrap().output;
        assert!(list.agents.is_empty());
    }

    fn page(core: &Core, writer: &Principal, area_id: &str, parent_id: Option<&str>, title: &str) -> String {
        use crate::ops::tree::{create_page, NewEntry};
        let input = NewEntry { area_id: area_id.into(), parent_id: parent_id.map(Into::into), title: title.into() };
        create_page(core, writer, input.into()).unwrap().output.id
    }

    fn of_node(area_id: &str, node_id: &str) -> GrantsOfArea {
        GrantsOfArea { area_id: area_id.into(), entry_id: Some(node_id.into()) }
    }

    fn on_node(area_id: &str, node_id: &str, holder: GrantHolder, role: Role) -> SetGrant {
        SetGrant { area_id: area_id.into(), entry_id: Some(node_id.into()), holder, role }
    }

    fn off_node(area_id: &str, node_id: &str, holder: GrantHolder) -> RemoveGrant {
        RemoveGrant { area_id: area_id.into(), entry_id: Some(node_id.into()), holder }
    }

    fn entry(node_id: &str) -> InheritanceOf {
        InheritanceOf { entry_id: node_id.into() }
    }

    /// Each Grant on a node as name, Role and whether it comes from being Admin of the Area.
    fn shown_on(core: &Core, admin: &Principal, area_id: &str, node_id: &str) -> Vec<(String, Role, bool)> {
        let list = list_grants(core, admin, of_node(area_id, node_id)).unwrap().output;
        list.grants.into_iter().map(|grant| (grant.name, grant.role, grant.area_admin)).collect()
    }

    /// The Role someone holds on a Page, or the kind of error they get opening it.
    fn role_on_page(core: &Core, principal: &Principal, page_id: &str) -> Result<Role, String> {
        let input = crate::ops::tree::PageId { id: page_id.into() };
        crate::ops::tree::get_page(core, principal, input).map(|page| page.output.role).map_err(|error| error.kind().to_string())
    }

    #[test]
    fn breaking_inheritance_copies_the_inherited_grants_which_then_change_apart_from_the_area() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let lin = member(&core, "Lin", false);
        let area_id = area(&core, &grace);
        set_grant(&core, &grace, to(&area_id, holder(&ken), Role::Write)).unwrap();
        let secret = page(&core, &grace, &area_id, None, "Salaries");

        break_inheritance(&core, &grace, entry(&secret)).unwrap();
        assert_eq!(
            shown_on(&core, &grace, &area_id, &secret),
            [("Grace".into(), Role::Admin, true), ("Ken".into(), Role::Write, false)]
        );

        set_grant(&core, &grace, on_node(&area_id, &secret, holder(&ken), Role::Read)).unwrap();
        set_grant(&core, &grace, to(&area_id, holder(&lin), Role::Write)).unwrap();

        assert_eq!(shown(&core, &grace, &area_id), [("Grace".into(), Role::Admin), ("Ken".into(), Role::Write), ("Lin".into(), Role::Write)]);
        assert_eq!(role_on_page(&core, &ken, &secret), Ok(Role::Read));
        assert_eq!(role_on_page(&core, &lin, &secret), Err("not_found".into()));
    }

    /// The titles someone finds, once the index has caught up.
    fn found(core: &Core, principal: &Principal, query: &str) -> Vec<String> {
        use crate::ops::search::{search, SearchQuery};
        core.catch_up_search().unwrap();
        let input = SearchQuery { query: query.into(), area_id: None, limit: None };
        search(core, principal, input).unwrap().output.results.into_iter().map(|result| result.title).collect()
    }

    #[test]
    fn grants_on_a_page_that_inherits_are_refused_until_its_inheritance_is_broken() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        let plain = page(&core, &grace, &area_id, None, "Plain");

        let refused = set_grant(&core, &grace, on_node(&area_id, &plain, holder(&ken), Role::Read)).unwrap_err();
        assert_eq!(refused.kind(), "conflict");
        assert!(refused.message().contains("Break its Inheritance"), "{}", refused.message());
        let listed = list_grants(&core, &grace, of_node(&area_id, &plain)).unwrap_err();
        assert_eq!(listed.kind(), "conflict");
    }

    #[test]
    fn own_grants_let_in_someone_the_area_does_not_and_search_finds_the_page_for_them() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let lin = member(&core, "Lin", false);
        let area_id = area(&core, &grace);
        let handbook = page(&core, &grace, &area_id, None, "Handbook");
        page(&core, &grace, &area_id, Some(&handbook), "Onboarding chapter");
        page(&core, &grace, &area_id, None, "Onboarding secrets");
        break_inheritance(&core, &grace, entry(&handbook)).unwrap();

        set_grant(&core, &grace, on_node(&area_id, &handbook, holder(&lin), Role::Write)).unwrap();

        assert_eq!(found(&core, &lin, "onboarding"), ["Onboarding chapter"]);
        assert_eq!(remove_grant(&core, &grace, off_node(&area_id, &handbook, holder(&lin))).unwrap().output.role, Some(Role::Admin));
        assert!(found(&core, &lin, "onboarding").is_empty());
    }

    #[test]
    fn an_admin_of_the_area_stays_admin_on_a_subtree_whose_own_grants_leave_them_out() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        set_grant(&core, &grace, to(&area_id, holder(&ken), Role::Admin)).unwrap();
        let secret = page(&core, &grace, &area_id, None, "Salaries");
        break_inheritance(&core, &grace, entry(&secret)).unwrap();

        let removed = remove_grant(&core, &grace, off_node(&area_id, &secret, holder(&ken))).unwrap_err();
        let lowered = set_grant(&core, &grace, on_node(&area_id, &secret, holder(&ken), Role::Read)).unwrap_err();

        assert_eq!((removed.kind(), lowered.kind()), ("conflict", "conflict"));
        assert_eq!(role_on_page(&core, &ken, &secret), Ok(Role::Admin));
        assert_eq!(found(&core, &ken, "salaries"), ["Salaries"]);
        assert_eq!(
            shown_on(&core, &ken, &area_id, &secret),
            [("Grace".into(), Role::Admin, true), ("Ken".into(), Role::Admin, true)]
        );
    }

    #[test]
    fn restoring_inheritance_drops_the_own_grants_and_only_an_admin_of_the_area_breaks_or_restores() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let lin = member(&core, "Lin", false);
        let area_id = area(&core, &grace);
        let team = page(&core, &grace, &area_id, None, "Team");
        let below = page(&core, &grace, &area_id, Some(&team), "Below");
        break_inheritance(&core, &grace, entry(&team)).unwrap();
        set_grant(&core, &grace, on_node(&area_id, &team, holder(&ken), Role::Admin)).unwrap();

        // Ken administers the Subtree's own Grants, but not its Inheritance.
        set_grant(&core, &ken, on_node(&area_id, &team, holder(&lin), Role::Read)).unwrap();
        assert_eq!(restore_inheritance(&core, &ken, entry(&team)).unwrap_err().kind(), "not_permitted");
        assert_eq!(break_inheritance(&core, &ken, entry(&below)).unwrap_err().kind(), "not_permitted");
        assert_eq!(break_inheritance(&core, &grace, entry(&team)).unwrap_err().kind(), "conflict");

        restore_inheritance(&core, &grace, entry(&team)).unwrap();

        assert_eq!(role_on_page(&core, &ken, &team), Err("not_found".into()));
        assert_eq!(role_on_page(&core, &lin, &below), Err("not_found".into()));
        assert_eq!(list_grants(&core, &grace, of_node(&area_id, &team)).unwrap_err().kind(), "conflict");
        assert_eq!(restore_inheritance(&core, &grace, entry(&team)).unwrap_err().kind(), "conflict");
        // Breaking it again starts from the Area's Grants, not the dropped ones.
        break_inheritance(&core, &grace, entry(&team)).unwrap();
        assert_eq!(shown_on(&core, &grace, &area_id, &team), [("Grace".into(), Role::Admin, true)]);
    }

    #[test]
    fn search_follows_breaking_and_restoring_inheritance() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        set_grant(&core, &grace, to(&area_id, holder(&ken), Role::Read)).unwrap();
        let folder = crate::ops::tree::create_folder(
            &core,
            &grace,
            crate::ops::tree::NewEntry { area_id: area_id.clone(), parent_id: None, title: "HR".into() },
        )
        .unwrap()
        .output
        .id;
        page(&core, &grace, &area_id, Some(&folder), "Salaries");
        assert_eq!(found(&core, &ken, "salaries"), ["Salaries"]);

        break_inheritance(&core, &grace, entry(&folder)).unwrap();
        remove_grant(&core, &grace, off_node(&area_id, &folder, holder(&ken))).unwrap();
        assert!(found(&core, &ken, "salaries").is_empty());
        assert_eq!(found(&core, &grace, "salaries"), ["Salaries"]);

        restore_inheritance(&core, &grace, entry(&folder)).unwrap();
        assert_eq!(found(&core, &ken, "salaries"), ["Salaries"]);
    }

    #[test]
    fn a_read_only_token_changes_no_grants_of_a_subtree() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        let secret = page(&core, &grace, &area_id, None, "Salaries");
        break_inheritance(&core, &grace, entry(&secret)).unwrap();
        let Principal::Member { id, .. } = &grace else { unreachable!() };
        let limits = crate::ops::TokenLimits { id: "t1".into(), read_only: true, areas: None };
        let through_token = Principal::Member { id: id.clone(), workspace_admin: false, session: None, token: Some(limits) };

        let refused = set_grant(&core, &through_token, on_node(&area_id, &secret, holder(&ken), Role::Read)).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        assert_eq!(restore_inheritance(&core, &through_token, entry(&secret)).unwrap_err().kind(), "not_permitted");
        let other_page = page(&core, &grace, &area_id, None, "Other");
        assert_eq!(break_inheritance(&core, &through_token, entry(&other_page)).unwrap_err().kind(), "not_permitted");

        // A Token limited to another Area does not even see the Page.
        let elsewhere = area(&core, &grace);
        let limits = crate::ops::TokenLimits { id: "t2".into(), read_only: false, areas: Some(vec![elsewhere]) };
        let limited = Principal::Member { id: id.clone(), workspace_admin: false, session: None, token: Some(limits) };
        assert_eq!(set_grant(&core, &limited, on_node(&area_id, &secret, holder(&ken), Role::Read)).unwrap_err().kind(), "not_found");
        assert_eq!(break_inheritance(&core, &limited, entry(&other_page)).unwrap_err().kind(), "not_found");
    }

    #[test]
    fn someone_made_admin_of_the_area_loses_their_own_grants_on_its_subtrees() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        set_grant(&core, &grace, to(&area_id, holder(&ken), Role::Read)).unwrap();
        let secret = page(&core, &grace, &area_id, None, "Salaries");
        break_inheritance(&core, &grace, entry(&secret)).unwrap();
        set_grant(&core, &grace, on_node(&area_id, &secret, holder(&ken), Role::Write)).unwrap();

        set_grant(&core, &grace, to(&area_id, holder(&ken), Role::Admin)).unwrap();
        set_grant(&core, &grace, to(&area_id, holder(&ken), Role::Read)).unwrap();

        // Stepping down again, Ken has nothing on the Subtree any more.
        assert_eq!(role_on_page(&core, &ken, &secret), Err("not_found".into()));
        assert_eq!(shown_on(&core, &grace, &area_id, &secret), [("Grace".into(), Role::Admin, true)]);
    }

    #[test]
    fn a_guest_and_a_standalone_agent_read_only_the_subtree_they_hold_a_grant_on() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ines = crate::ops::testing::guest(&core, "Ines");
        let reviewer = agent(&core, "Reviewer");
        let robot = Principal::Agent {
            id: reviewer.clone(),
            token: crate::ops::TokenLimits { id: "t1".into(), read_only: false, areas: None },
        };
        let area_id = area(&core, &grace);
        let shared = page(&core, &grace, &area_id, None, "Shared notes");
        page(&core, &grace, &area_id, None, "Internal notes");
        break_inheritance(&core, &grace, entry(&shared)).unwrap();

        let Principal::Member { id: ines_id, .. } = &ines else { unreachable!() };
        set_grant(&core, &grace, on_node(&area_id, &shared, GrantHolder::Member { member_id: ines_id.clone() }, Role::Read)).unwrap();
        set_grant(&core, &grace, on_node(&area_id, &shared, GrantHolder::Agent { agent_id: reviewer }, Role::Write)).unwrap();

        assert_eq!(found(&core, &ines, "notes"), ["Shared notes"]);
        assert_eq!(found(&core, &robot, "notes"), ["Shared notes"]);
    }

    #[test]
    fn a_subtree_moved_to_another_area_drops_its_own_grants_and_one_moved_within_keeps_them() {
        use crate::ops::moves::{move_entry, MoveEntry, Place};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        let other = area(&core, &grace);
        let team = page(&core, &grace, &area_id, None, "Team");
        let elsewhere = page(&core, &grace, &area_id, None, "Elsewhere");
        break_inheritance(&core, &grace, entry(&team)).unwrap();
        set_grant(&core, &grace, on_node(&area_id, &team, holder(&ken), Role::Read)).unwrap();

        let place = |area_id: &str, parent_id: Option<&str>| Place { area_id: area_id.into(), parent_id: parent_id.map(Into::into), before_id: None };
        let within = move_entry(&core, &grace, MoveEntry { id: team.clone(), to: place(&area_id, Some(&elsewhere)) }).unwrap().output;
        assert!(!within.dropped_own_grants);
        assert_eq!(found(&core, &ken, "team"), ["Team"]);

        let away = move_entry(&core, &grace, MoveEntry { id: team.clone(), to: place(&other, None) }).unwrap().output;
        assert!(away.dropped_own_grants);
        assert!(found(&core, &ken, "team").is_empty());
        assert_eq!(list_grants(&core, &grace, of_node(&other, &team)).unwrap_err().kind(), "conflict");
    }

    #[test]
    fn a_personal_area_cannot_break_inheritance() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let personal = crate::ops::testing::personal_area(&core, &grace);
        let diary = page(&core, &grace, &personal, None, "Diary");

        assert_eq!(break_inheritance(&core, &grace, entry(&diary)).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn changing_grants_tells_open_editors_to_check_their_access_again() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace);
        let ken_holder = holder(&ken);
        let mut watching = core.watch_access();

        set_grant(&core, &grace, to(&area_id, ken_holder.clone(), Role::Write)).unwrap();
        assert!(watching.has_changed().unwrap());
        watching.mark_unchanged();

        list_grants(&core, &grace, GrantsOfArea { area_id: area_id.clone(), entry_id: None }).unwrap();
        assert!(!watching.has_changed().unwrap());

        remove_grant(&core, &grace, RemoveGrant { area_id, entry_id: None, holder: ken_holder }).unwrap();
        assert!(watching.has_changed().unwrap());
    }
}
