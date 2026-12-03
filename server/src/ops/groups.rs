//! Groups: Members put together so that a Grant can name them all, and
//! access follows teams instead of being given person by person. Workspace
//! Admins manage them by hand, or tie one to a group at the Identity
//! Provider, which then fills it each time someone signs in through it;
//! every Member sees them.
//!
//! Who is in a Group is read each time access is decided
//! (`permissions::holders_of`), so nothing about it is cached anywhere.

use super::accounts::{random_hex, Nothing};
use super::grants::GrantableGroup;
use super::permissions::{self, Holder};
use super::{areas, Catalogue, Core, OpError, OpResult, Principal};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue
        .add(
            "list_groups",
            "Lists every Group by name with the Members in it, deactivated ones included and marked as such. Every Member sees the Groups; a Guest and a standalone Agent get none. A Workspace Admin is also told on how many Areas and Subtrees each Group holds a Role.",
            list_groups,
        )
        .changes = false;
    catalogue
        .add(
            "get_group",
            "Gets one Group with the Members in it, as list_groups does. A Guest and a standalone Agent find no Group.",
            get_group,
        )
        .changes = false;
    catalogue.add(
        "create_group",
        "Creates an empty Group, which a Grant can then name so the Members in it hold that Role. Its name is unique in the Workspace, ignoring upper and lower case. Only for a Workspace Admin.",
        create_group,
    );
    catalogue.add(
        "rename_group",
        "Renames a Group; its Grants and Members stay. Only for a Workspace Admin.",
        rename_group,
    );
    catalogue.add(
        "delete_group",
        "Deletes a Group and every Grant it holds: the Members in it lose at once what only the Group gave them. Only for a Workspace Admin.",
        delete_group,
    );
    catalogue.add(
        "add_group_member",
        "Puts a Member in a Group: they hold every Role the Group holds, for as long as they are in it. Only Members can be in a Group, not Guests or standalone Agents. Adding someone already in it changes nothing. Only for a Workspace Admin.",
        add_group_member,
    );
    catalogue.add(
        "remove_group_member",
        "Takes a Member out of a Group: what only the Group gave them is out of their reach at once, for their Tokens too. Only for a Workspace Admin.",
        remove_group_member,
    );
    catalogue.add(
        "tie_group",
        "Ties a Group to a group at the Identity Provider, by the provider's name or ID for it: from then on its Members come from the provider, each time someone signs in through it, and are not changed by hand. The Members it has stay until each next signs in. Two Groups cannot be tied to the same group. With provider_group null the Group is untied again: its Members stay and are changed by hand from then on. A Group can be tied only when the provider sends people's groups. Only for a Workspace Admin.",
        tie_group,
    );
}

/// A Group with the Members in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Group {
    pub id: String,
    pub name: String,
    /// By name.
    pub members: Vec<GroupMember>,
    /// On how many Areas and Subtrees the Group holds a Role. Only for a
    /// Workspace Admin; absent for anyone else.
    pub granted_on: Option<u32>,
    /// The provider's name or ID for the group at the Identity Provider
    /// this Group is tied to, if it is. Its Members then come from the
    /// provider each time someone signs in through it, and are not changed
    /// by hand.
    pub provider_group: Option<String>,
}

/// A Member in a Group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GroupMember {
    pub id: String,
    pub name: String,
    /// False once the Member has been deactivated: they stay in the Group
    /// but have no access.
    pub active: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GroupList {
    /// By name.
    pub groups: Vec<Group>,
    /// The name of the Identity Provider a Group can be tied to, when it
    /// sends people's groups. Only for a Workspace Admin; absent for anyone
    /// else, and when no Group can be tied.
    pub identity_provider: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct NewGroup {
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GroupId {
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RenameGroup {
    pub id: String,
    pub name: String,
}

/// A Group and the group at the Identity Provider to tie it to.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct TieGroup {
    pub id: String,
    /// The provider's name or ID for the group, exactly as its ID tokens
    /// list it, such as `staff` or an Entra ID object ID. Null unties the
    /// Group.
    pub provider_group: Option<String>,
}

/// A Member and a Group to put them in or take them out of.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct GroupMembership {
    pub group_id: String,
    pub member_id: String,
}

/// Long enough for any sensible name, short enough to fit a list.
const MAX_NAME_LENGTH: usize = 200;

/// Longer than any group name or ID a provider sends.
const MAX_PROVIDER_GROUP_LENGTH: usize = 500;

pub fn list_groups(core: &Core, principal: &Principal, _: Nothing) -> OpResult<GroupList> {
    areas::signed_in(principal)?;
    let db = core.db();
    if !sees_groups(&db, principal)? {
        return Ok(GroupList { groups: Vec::new(), identity_provider: None }.into());
    }
    let mut statement = db.prepare("SELECT id FROM groups ORDER BY name COLLATE NOCASE, id")?;
    let ids = statement.query_map([], |row| row.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    let groups = ids.iter().map(|id| group(&db, principal, id)).collect::<Result<_, _>>()?;
    let identity_provider = tying_offered_by(core).filter(|_| principal.acts_as_workspace_admin()).map(String::from);
    Ok(GroupList { groups, identity_provider }.into())
}

pub fn get_group(core: &Core, principal: &Principal, input: GroupId) -> OpResult<Group> {
    areas::signed_in(principal)?;
    let db = core.db();
    if !sees_groups(&db, principal)? {
        return Err(no_such_group());
    }
    existing(&db, &input.id)?;
    Ok(group(&db, principal, &input.id)?.into())
}

pub fn create_group(core: &Core, principal: &Principal, input: NewGroup) -> OpResult<Group> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    let name = valid_name(&input.name)?;
    name_is_free(&transaction, &name, None)?;
    let id = random_hex(16)?;
    transaction.execute(
        "INSERT INTO groups (id, name, created_at) VALUES (?1, ?2, ?3)",
        rusqlite::params![id, name, core.now()],
    )?;
    let created = group(&transaction, principal, &id)?;
    transaction.commit()?;
    Ok(created.into())
}

pub fn rename_group(core: &Core, principal: &Principal, input: RenameGroup) -> OpResult<Group> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    existing(&transaction, &input.id)?;
    let name = valid_name(&input.name)?;
    name_is_free(&transaction, &name, Some(&input.id))?;
    transaction.execute("UPDATE groups SET name = ?1 WHERE id = ?2", rusqlite::params![name, input.id])?;
    let renamed = group(&transaction, principal, &input.id)?;
    transaction.commit()?;
    Ok(renamed.into())
}

pub fn delete_group(core: &Core, principal: &Principal, input: GroupId) -> OpResult<()> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    existing(&transaction, &input.id)?;
    // `grants.holder` has no foreign key, so the Grants go here.
    transaction.execute("DELETE FROM grants WHERE holder = ?1", [Holder::Group(input.id.clone()).stored()])?;
    transaction.execute("DELETE FROM groups WHERE id = ?1", [&input.id])?;
    transaction.commit()?;
    core.access_changed();
    Ok(().into())
}

pub fn add_group_member(core: &Core, principal: &Principal, input: GroupMembership) -> OpResult<Group> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    existing(&transaction, &input.group_id)?;
    filled_by_hand(&transaction, &input.group_id)?;
    let member: Option<(bool, bool)> = transaction
        .query_row(
            "SELECT guest, deactivated_at IS NULL FROM members WHERE id = ?1",
            [&input.member_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match member {
        Some((true, _)) => {
            return Err(OpError::Conflict(
                "A Guest cannot be in a Group, since a Group's Grants are for Members. Give the Guest a Role by name, or make them a Member first.".into(),
            ))
        }
        Some((false, false)) => {
            return Err(OpError::Conflict("A deactivated Member cannot be put in a Group.".into()))
        }
        Some((false, true)) => {}
        None => {
            let agent: bool = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM agents WHERE id = ?1)",
                [&input.member_id],
                |row| row.get(0),
            )?;
            return Err(if agent {
                OpError::Conflict(
                    "An Agent cannot be in a Group, since it holds only the Roles given to it by name. Give it a Role by name instead.".into(),
                )
            } else {
                OpError::NotFound("There is no such Member.".into())
            });
        }
    }
    transaction.execute(
        "INSERT OR IGNORE INTO group_members (group_id, member_id) VALUES (?1, ?2)",
        [&input.group_id, &input.member_id],
    )?;
    let changed = group(&transaction, principal, &input.group_id)?;
    transaction.commit()?;
    core.access_changed();
    Ok(changed.into())
}

pub fn remove_group_member(core: &Core, principal: &Principal, input: GroupMembership) -> OpResult<Group> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    existing(&transaction, &input.group_id)?;
    filled_by_hand(&transaction, &input.group_id)?;
    let removed = transaction.execute(
        "DELETE FROM group_members WHERE group_id = ?1 AND member_id = ?2",
        [&input.group_id, &input.member_id],
    )?;
    if removed == 0 {
        return Err(OpError::NotFound("This Member is not in the Group.".into()));
    }
    let changed = group(&transaction, principal, &input.group_id)?;
    transaction.commit()?;
    // Open editors of whoever left check their access again.
    core.access_changed();
    Ok(changed.into())
}

pub fn tie_group(core: &Core, principal: &Principal, input: TieGroup) -> OpResult<Group> {
    require_workspace_admin(principal)?;
    let mut db = core.db();
    let transaction = db.transaction()?;
    existing(&transaction, &input.id)?;
    let provider_group = match &input.provider_group {
        // Untying works without the provider too, so a Group tied before
        // its settings went can be filled by hand again.
        None => None,
        Some(written) => {
            if tying_offered_by(core).is_none() {
                return Err(OpError::Conflict(
                    "A Group can be tied only once the Identity Provider sends people's groups, which whoever runs Turtle sets up.".into(),
                ));
            }
            let value = valid_provider_group(written)?;
            let taken: Option<String> = transaction
                .query_row(
                    "SELECT name FROM groups WHERE provider_group = ?1 AND id <> ?2",
                    [&value, &input.id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(other) = taken {
                return Err(OpError::Conflict(format!(
                    "{other} is already tied to {value}. A group at the Identity Provider fills one Group only."
                )));
            }
            Some(value)
        }
    };
    transaction.execute("UPDATE groups SET provider_group = ?1 WHERE id = ?2", rusqlite::params![provider_group, input.id])?;
    let tied = group(&transaction, principal, &input.id)?;
    transaction.commit()?;
    Ok(tied.into())
}

/// Brings someone who signed in through the Identity Provider in line with
/// what it says they are in: into every tied Group whose value `listed`
/// holds, compared exactly, and out of every other tied Group. Groups that
/// are not tied stay as they are, and a Guest is put in none. Returns
/// whether anything changed.
pub(super) fn follow_provider(db: &Connection, member_id: &str, listed: &[String]) -> rusqlite::Result<bool> {
    let guest = permissions::is_guest_account(db, member_id)?;
    let mut statement = db.prepare("SELECT id, provider_group FROM groups WHERE provider_group IS NOT NULL")?;
    let tied = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut changed = 0;
    for (group_id, value) in tied {
        changed += if !guest && listed.contains(&value) {
            db.execute("INSERT OR IGNORE INTO group_members (group_id, member_id) VALUES (?1, ?2)", [&group_id, member_id])?
        } else {
            db.execute("DELETE FROM group_members WHERE group_id = ?1 AND member_id = ?2", [&group_id, member_id])?
        };
    }
    Ok(changed > 0)
}

/// The name of the Identity Provider, when it sends people's groups, so
/// that a Group can be tied to one of them.
fn tying_offered_by(core: &Core) -> Option<&str> {
    core.identity_provider().filter(|provider| provider.groups_claim.is_some()).map(|provider| provider.name.as_str())
}

/// Refuses to change the Members of a Group tied to the Identity Provider
/// by hand, so there is one answer to why someone is in it.
fn filled_by_hand(db: &Connection, id: &str) -> Result<(), OpError> {
    let (name, tied): (String, bool) =
        db.query_row("SELECT name, provider_group IS NOT NULL FROM groups WHERE id = ?1", [id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    if tied {
        return Err(OpError::Conflict(format!(
            "The Members of {name} come from the Identity Provider each time someone signs in through it. Untie the Group to change them by hand."
        )));
    }
    Ok(())
}

fn valid_provider_group(written: &str) -> Result<String, OpError> {
    let value = written.trim();
    if value.is_empty() {
        return Err(OpError::InvalidInput("Enter the Identity Provider's name or ID for the group.".into()));
    }
    if value.chars().count() > MAX_PROVIDER_GROUP_LENGTH {
        return Err(OpError::InvalidInput(format!(
            "Enter the provider's name or ID for the group, which has at most {MAX_PROVIDER_GROUP_LENGTH} characters."
        )));
    }
    Ok(value.to_string())
}

/// Whether the principal sees Groups: a Member, through whatever session or
/// Token. A Guest does not, nor does a standalone Agent, which holds only
/// the Roles given to it by name.
pub(super) fn sees_groups(db: &Connection, principal: &Principal) -> rusqlite::Result<bool> {
    Ok(matches!(principal, Principal::Member { .. }) && !permissions::is_guest(db, principal)?)
}

/// Refuses a Group that does not exist.
pub(super) fn existing(db: &Connection, id: &str) -> Result<(), OpError> {
    let exists: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM groups WHERE id = ?1)", [id], |row| row.get(0))?;
    if exists {
        Ok(())
    } else {
        Err(no_such_group())
    }
}

/// Every Group, to choose whom to give a Role.
pub(super) fn grantable(db: &Connection) -> rusqlite::Result<Vec<GrantableGroup>> {
    let mut statement = db.prepare(
        "SELECT groups.id, groups.name,
                (SELECT COUNT(*) FROM group_members JOIN members ON members.id = group_members.member_id
                 WHERE group_members.group_id = groups.id AND members.deactivated_at IS NULL)
         FROM groups ORDER BY groups.name COLLATE NOCASE, groups.id",
    )?;
    let groups = statement.query_map([], |row| Ok(GrantableGroup { id: row.get(0)?, name: row.get(1)?, member_count: row.get(2)? }))?;
    groups.collect()
}

/// A Group's name and the names of the active Members in it, who hold what
/// it is given.
pub(super) fn name_and_active_members(db: &Connection, id: &str) -> rusqlite::Result<(String, Vec<String>)> {
    let name = db.query_row("SELECT name FROM groups WHERE id = ?1", [id], |row| row.get(0))?;
    let members = members_of(db, id)?.into_iter().filter(|member| member.active).map(|member| member.name).collect();
    Ok((name, members))
}

fn group(db: &Connection, principal: &Principal, id: &str) -> rusqlite::Result<Group> {
    let (name, provider_group) =
        db.query_row("SELECT name, provider_group FROM groups WHERE id = ?1", [id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    let granted_on = if principal.acts_as_workspace_admin() {
        let count = db.query_row(
            "SELECT COUNT(*) FROM grants WHERE holder = ?1",
            [Holder::Group(id.to_string()).stored()],
            |row| row.get(0),
        )?;
        Some(count)
    } else {
        None
    };
    Ok(Group { id: id.to_string(), name, members: members_of(db, id)?, granted_on, provider_group })
}

fn members_of(db: &Connection, id: &str) -> rusqlite::Result<Vec<GroupMember>> {
    let mut statement = db.prepare(
        "SELECT members.id, members.name, members.deactivated_at IS NULL
         FROM group_members JOIN members ON members.id = group_members.member_id
         WHERE group_members.group_id = ?1
         ORDER BY members.name COLLATE NOCASE, members.id",
    )?;
    let members = statement.query_map([id], |row| Ok(GroupMember { id: row.get(0)?, name: row.get(1)?, active: row.get(2)? }))?;
    members.collect()
}

/// Refuses a name another Group has, ignoring upper and lower case.
fn name_is_free(db: &Connection, name: &str, except: Option<&str>) -> Result<(), OpError> {
    let mut statement = db.prepare("SELECT id, name FROM groups")?;
    let wanted = name.to_lowercase();
    for row in statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
        let (id, taken) = row?;
        if Some(id.as_str()) != except && taken.to_lowercase() == wanted {
            return Err(OpError::Conflict(format!("There already is a Group called {taken}. Choose another name.")));
        }
    }
    Ok(())
}

fn valid_name(name: &str) -> Result<String, OpError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(OpError::InvalidInput("Enter a name for the Group.".into()));
    }
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(OpError::InvalidInput(format!("Choose a name of at most {MAX_NAME_LENGTH} characters.")));
    }
    Ok(name.to_string())
}

fn no_such_group() -> OpError {
    OpError::NotFound("There is no such Group.".into())
}

/// Only a Workspace Admin manages Groups.
fn require_workspace_admin(principal: &Principal) -> Result<(), OpError> {
    super::require_workspace_admin(principal, "Only a Workspace Admin can manage Groups.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::testing::{fresh, guest, member};

    fn id_of(principal: &Principal) -> String {
        let Principal::Member { id, .. } = principal else { panic!("not a Member") };
        id.clone()
    }

    fn create(core: &Core, by: &Principal, name: &str) -> Result<Group, OpError> {
        create_group(core, by, NewGroup { name: name.into() }).map(|reply| reply.output)
    }

    fn add(core: &Core, by: &Principal, group: &Group, who: &str) -> Result<Group, OpError> {
        add_group_member(core, by, GroupMembership { group_id: group.id.clone(), member_id: who.into() }).map(|reply| reply.output)
    }

    /// Each Group's name with the names of the Members in it, as `viewer` lists them.
    fn listed(core: &Core, viewer: &Principal) -> Vec<(String, Vec<String>)> {
        let list = list_groups(core, viewer, Nothing {}).unwrap().output;
        list.groups.into_iter().map(|group| (group.name, group.members.into_iter().map(|member| member.name).collect())).collect()
    }

    #[test]
    fn a_workspace_admin_creates_renames_and_deletes_a_group_and_sets_its_members() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let lin = member(&core, "Lin", false);

        let platform = create(&core, &ada, " Platform ").unwrap();
        assert_eq!((platform.name.as_str(), platform.members.len(), platform.granted_on), ("Platform", 0, Some(0)));
        add(&core, &ada, &platform, &id_of(&lin)).unwrap();
        add(&core, &ada, &platform, &id_of(&ken)).unwrap();
        add(&core, &ada, &platform, &id_of(&ken)).unwrap();
        let design = create(&core, &ada, "Design").unwrap();
        let renamed = rename_group(&core, &ada, RenameGroup { id: platform.id.clone(), name: "Infrastructure".into() }).unwrap().output;
        assert_eq!(renamed.name, "Infrastructure");
        assert_eq!(listed(&core, &ada), [("Design".into(), vec![]), ("Infrastructure".into(), vec!["Ken".into(), "Lin".into()])]);

        let removal = GroupMembership { group_id: platform.id.clone(), member_id: id_of(&ken) };
        let after = remove_group_member(&core, &ada, removal).unwrap().output;
        assert_eq!(after.members.iter().map(|member| member.name.as_str()).collect::<Vec<_>>(), ["Lin"]);
        let again = GroupMembership { group_id: platform.id.clone(), member_id: id_of(&ken) };
        assert_eq!(remove_group_member(&core, &ada, again).unwrap_err().kind(), "not_found");

        delete_group(&core, &ada, GroupId { id: design.id.clone() }).unwrap();
        assert_eq!(listed(&core, &ada), [("Infrastructure".into(), vec!["Lin".into()])]);
        assert_eq!(get_group(&core, &ada, GroupId { id: design.id }).unwrap_err().kind(), "not_found");
    }

    #[test]
    fn only_a_workspace_admin_manages_groups() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        // Grace is Admin of an Area, but not Workspace Admin.
        let grace = member(&core, "Grace", false);
        crate::ops::areas::create_area(&core, &grace, crate::ops::areas::NewArea { name: "Engineering".into() }).unwrap();
        let platform = create(&core, &ada, "Platform").unwrap();

        for caller in [&grace, &Principal::Anonymous] {
            assert_eq!(create(&core, caller, "Mine").unwrap_err().kind(), "not_permitted");
            let rename = RenameGroup { id: platform.id.clone(), name: "Mine".into() };
            assert_eq!(rename_group(&core, caller, rename).unwrap_err().kind(), "not_permitted");
            assert_eq!(add(&core, caller, &platform, &id_of(&grace)).unwrap_err().kind(), "not_permitted");
            let removal = GroupMembership { group_id: platform.id.clone(), member_id: id_of(&grace) };
            assert_eq!(remove_group_member(&core, caller, removal).unwrap_err().kind(), "not_permitted");
            assert_eq!(delete_group(&core, caller, GroupId { id: platform.id.clone() }).unwrap_err().kind(), "not_permitted");
        }
        assert_eq!(listed(&core, &ada), [("Platform".into(), vec![])]);
    }

    #[test]
    fn a_name_that_differs_only_in_case_is_refused() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let platform = create(&core, &ada, "Platform").unwrap();
        let design = create(&core, &ada, "Design").unwrap();

        let refused = create(&core, &ada, "PLATFORM").unwrap_err();
        assert_eq!((refused.kind(), refused.message()), ("conflict", "There already is a Group called Platform. Choose another name."));
        // Beyond ASCII too.
        create(&core, &ada, "Ärzte").unwrap();
        assert_eq!(create(&core, &ada, "ÄRZTE").unwrap_err().kind(), "conflict");
        let rename = RenameGroup { id: design.id.clone(), name: "platform".into() };
        assert_eq!(rename_group(&core, &ada, rename).unwrap_err().kind(), "conflict");
        // A Group keeps its own name in another case.
        let rename = RenameGroup { id: platform.id.clone(), name: "PLATFORM".into() };
        assert_eq!(rename_group(&core, &ada, rename).unwrap().output.name, "PLATFORM");
        assert_eq!(create(&core, &ada, "  ").unwrap_err().kind(), "invalid_input");
    }

    #[test]
    fn a_guest_an_agent_and_a_deactivated_member_cannot_be_added() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let gus = guest(&core, "Gus");
        let ken = member(&core, "Ken", false);
        let reviewer = crate::ops::agents::create_agent(&core, &ada, crate::ops::agents::NewAgent { name: "Reviewer".into() }).unwrap().output;
        let platform = create(&core, &ada, "Platform").unwrap();

        let refused = add(&core, &ada, &platform, &id_of(&gus)).unwrap_err();
        assert_eq!(refused.kind(), "conflict");
        assert!(refused.message().starts_with("A Guest cannot be in a Group"), "{}", refused.message());
        let refused = add(&core, &ada, &platform, &reviewer.id).unwrap_err();
        assert_eq!(refused.kind(), "conflict");
        assert!(refused.message().starts_with("An Agent cannot be in a Group"), "{}", refused.message());
        assert_eq!(add(&core, &ada, &platform, "made-up").unwrap_err().kind(), "not_found");

        crate::ops::members::deactivate_member(&core, &ada, crate::ops::members::MemberId { id: id_of(&ken) }).unwrap();
        assert_eq!(add(&core, &ada, &platform, &id_of(&ken)).unwrap_err().kind(), "conflict");
        assert_eq!(listed(&core, &ada), [("Platform".into(), vec![])]);
    }

    #[test]
    fn a_deactivated_member_stays_in_their_groups_marked_as_such() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let platform = create(&core, &ada, "Platform").unwrap();
        add(&core, &ada, &platform, &id_of(&ken)).unwrap();

        crate::ops::members::deactivate_member(&core, &ada, crate::ops::members::MemberId { id: id_of(&ken) }).unwrap();

        let group = get_group(&core, &ada, GroupId { id: platform.id }).unwrap().output;
        assert_eq!(group.members, [GroupMember { id: id_of(&ken), name: "Ken".into(), active: false }]);
    }

    #[test]
    fn every_member_sees_the_groups_and_a_guest_or_a_standalone_agent_none() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let gus = guest(&core, "Gus");
        let platform = create(&core, &ada, "Platform").unwrap();
        add(&core, &ada, &platform, &id_of(&ken)).unwrap();
        let reviewer = crate::ops::agents::create_agent(&core, &ada, crate::ops::agents::NewAgent { name: "Reviewer".into() }).unwrap().output;
        let token = crate::ops::tokens::NewToken { name: "Reviewer".into(), read_only: false, area_ids: None, expires_at: None, agent_id: Some(reviewer.id) };
        let value = crate::ops::tokens::create_token(&core, &ada, token).unwrap().output.value;
        let agent = crate::ops::tokens::principal_for_token(&core, &value).unwrap().unwrap();

        assert_eq!(listed(&core, &ken), [("Platform".into(), vec!["Ken".into()])]);
        // Only a Workspace Admin is told where a Group holds Roles.
        assert_eq!(get_group(&core, &ken, GroupId { id: platform.id.clone() }).unwrap().output.granted_on, None);
        for outsider in [&gus, &agent] {
            assert!(listed(&core, outsider).is_empty());
            assert_eq!(get_group(&core, outsider, GroupId { id: platform.id.clone() }).unwrap_err().kind(), "not_found");
        }
        assert_eq!(list_groups(&core, &Principal::Anonymous, Nothing {}).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn a_guest_made_a_member_can_be_put_in_a_group_but_is_not_put_in_one_by_itself() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let gus = guest(&core, "Gus");
        let platform = create(&core, &ada, "Platform").unwrap();

        crate::ops::members::make_member(&core, &ada, crate::ops::members::MemberId { id: id_of(&gus) }).unwrap();
        assert_eq!(listed(&core, &ada), [("Platform".into(), vec![])]);
        add(&core, &ada, &platform, &id_of(&gus)).unwrap();
        assert_eq!(listed(&core, &ada), [("Platform".into(), vec!["Gus".into()])]);
    }

    #[test]
    fn changing_who_is_in_a_group_tells_open_editors_to_check_their_access_again() {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let platform = create(&core, &ada, "Platform").unwrap();
        let mut watching = core.watch_access();

        add(&core, &ada, &platform, &id_of(&ken)).unwrap();
        assert!(watching.has_changed().unwrap());
        watching.mark_unchanged();
        let removal = GroupMembership { group_id: platform.id.clone(), member_id: id_of(&ken) };
        remove_group_member(&core, &ada, removal).unwrap();
        assert!(watching.has_changed().unwrap());
        watching.mark_unchanged();
        delete_group(&core, &ada, GroupId { id: platform.id }).unwrap();
        assert!(watching.has_changed().unwrap());
    }
}
