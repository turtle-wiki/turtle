//! Permissions: answers what Role a principal holds on a node. Operations ask
//! here; nothing else decides access.
//!
//! A Grant gives a Role on a node to a holder. A node takes its Grants from
//! the nearest node at or above it that broke Inheritance, or from the root of
//! its Area (see `governing_node`). Whoever is Admin on the root, an Admin of
//! the Area, holds the Admin Role on every node of the Area whatever the
//! Grants beneath say, so no Subtree can lock them out.

use super::Principal;
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The level of access on an Area or Subtree. Each includes the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Read,
    Write,
    Admin,
}

impl Role {
    pub(super) fn stored(self) -> &'static str {
        match self {
            Role::Read => "read",
            Role::Write => "write",
            Role::Admin => "admin",
        }
    }

    pub(super) fn from_stored(stored: &str) -> Option<Role> {
        match stored {
            "read" => Some(Role::Read),
            "write" => Some(Role::Write),
            "admin" => Some(Role::Admin),
            _ => None,
        }
    }

    fn from_rank(rank: i64) -> Option<Role> {
        match rank {
            1 => Some(Role::Read),
            2 => Some(Role::Write),
            3 => Some(Role::Admin),
            _ => None,
        }
    }
}

/// Who a Grant is given to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    Member(String),
    /// A standalone Agent.
    Agent(String),
    /// Every Member; never a standalone Agent.
    AllMembers,
    /// Every Member in the Group, for as long as they are in it.
    Group(String),
}

impl Holder {
    pub(super) fn stored(&self) -> String {
        match self {
            Holder::Member(id) => format!("member:{id}"),
            Holder::Agent(id) => format!("agent:{id}"),
            Holder::AllMembers => "all_members".into(),
            Holder::Group(id) => format!("group:{id}"),
        }
    }

    fn from_stored(stored: &str) -> Option<Holder> {
        match stored.split_once(':') {
            Some(("member", id)) => Some(Holder::Member(id.to_string())),
            Some(("agent", id)) => Some(Holder::Agent(id.to_string())),
            Some(("group", id)) => Some(Holder::Group(id.to_string())),
            None if stored == "all_members" => Some(Holder::AllMembers),
            _ => None,
        }
    }
}

/// Gives a holder a Role on a node, replacing any Role they held there.
pub fn grant(db: &Connection, node_id: &str, holder: &Holder, role: Role) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO grants (node_id, holder, role) VALUES (?1, ?2, ?3)
         ON CONFLICT (node_id, holder) DO UPDATE SET role = excluded.role",
        rusqlite::params![node_id, holder.stored(), role.stored()],
    )?;
    Ok(())
}

/// Takes away the Grant a holder has on a node. Says whether there was one.
pub fn revoke(db: &Connection, node_id: &str, holder: &Holder) -> rusqlite::Result<bool> {
    let removed = db.execute(
        "DELETE FROM grants WHERE node_id = ?1 AND holder = ?2",
        rusqlite::params![node_id, holder.stored()],
    )?;
    Ok(removed > 0)
}

/// The Grants given on a node itself, not the ones it inherits.
pub fn grants_on(db: &Connection, node_id: &str) -> anyhow::Result<Vec<(Holder, Role)>> {
    let mut statement = db.prepare("SELECT holder, role FROM grants WHERE node_id = ?1")?;
    let rows = statement.query_map([node_id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
    let mut grants = Vec::new();
    for row in rows {
        let (holder, role) = row?;
        let parsed = Holder::from_stored(&holder).zip(Role::from_stored(&role));
        grants.push(parsed.ok_or_else(|| anyhow::anyhow!("node {node_id} has the unreadable Grant {holder} {role}"))?);
    }
    Ok(grants)
}

/// The Role a principal holds on a node, or `None` for no access. A node that
/// does not exist gives no access to anyone. A Token only ever lowers what its
/// owner holds: to nothing outside its Areas, to Read if it is read-only.
pub fn role_on(db: &Connection, principal: &Principal, node_id: &str) -> rusqlite::Result<Option<Role>> {
    // What is in the Trash is out of reach until it is restored, whatever
    // Role was held on it; the Trash's own operations ask `role_regardless_of_trash`.
    if in_trash(db, node_id)? {
        return Ok(None);
    }
    role_regardless_of_trash(db, principal, node_id)
}

/// The Role a principal would hold on a node if nothing above it were in the
/// Trash: what lets them see and restore it there.
pub fn role_regardless_of_trash(db: &Connection, principal: &Principal, node_id: &str) -> rusqlite::Result<Option<Role>> {
    let role = owners_role_on(db, principal, node_id)?;
    let Some(token) = principal.token() else { return Ok(role) };
    if let Some(areas) = &token.areas {
        let area_id: Option<String> = db
            .query_row("SELECT area_id FROM nodes WHERE id = ?1", [node_id], |row| row.get(0))
            .optional()?;
        if !area_id.is_some_and(|area_id| areas.contains(&area_id)) {
            return Ok(None);
        }
    }
    Ok(if token.read_only { role.map(|role| role.min(Role::Read)) } else { role })
}

/// Whether a node is in the Trash: it, or a node above it, was moved there,
/// or its Area was deleted.
pub fn in_trash(db: &Connection, node_id: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "WITH RECURSIVE upward (id, parent_id, area_id) AS (
             SELECT id, parent_id, area_id FROM nodes WHERE id = ?1
             UNION ALL
             SELECT nodes.id, nodes.parent_id, nodes.area_id
             FROM nodes JOIN upward ON nodes.id = upward.parent_id
         )
         SELECT EXISTS (SELECT 1 FROM upward JOIN trash ON trash.node_id = upward.id)
             OR EXISTS (SELECT 1 FROM upward JOIN deleted_areas ON deleted_areas.area_id = upward.area_id)",
        [node_id],
        |row| row.get(0),
    )
}

/// The Role the Member or Agent behind a principal holds on a node, whatever
/// Token they act through.
fn owners_role_on(db: &Connection, principal: &Principal, node_id: &str) -> rusqlite::Result<Option<Role>> {
    // Anyone reads a Public Turtle, but no Personal Area in it (ADR-0015).
    if matches!(principal, Principal::PublicReader) {
        let in_other_area: bool = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM nodes JOIN areas ON areas.id = nodes.area_id
                            WHERE nodes.id = ?1 AND areas.personal_member_id IS NULL)",
            [node_id],
            |row| row.get(0),
        )?;
        return Ok(in_other_area.then_some(Role::Read));
    }
    if let Principal::ShareReader { root_id, .. } = principal {
        return Ok(shares(db, root_id, node_id)?.then_some(Role::Read));
    }
    let holders = holders_of(db, principal)?;
    if holders.is_empty() {
        return Ok(None);
    }
    // A Personal Area answers to its Member alone (ADR-0008): no Grant
    // reaches into it, and being Workspace Admin does not either.
    if let Some(owner) = personal_member_of(db, node_id)? {
        return Ok(matches!(principal, Principal::Member { id, .. } if *id == owner).then_some(Role::Admin));
    }
    if matches!(principal, Principal::Member { workspace_admin: true, .. }) {
        let exists: bool = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM nodes WHERE id = ?1)",
            [node_id],
            |row| row.get(0),
        )?;
        return Ok(exists.then_some(Role::Admin));
    }
    let Some(governing) = governing_node(db, node_id)? else { return Ok(None) };
    let role = highest_role_on(db, &governing, &holders)?;
    if role == Some(Role::Admin) {
        return Ok(role);
    }
    // An Admin of the Area is Admin on every Subtree of it.
    let root = root_of_area_of(db, node_id)?;
    if root != governing && highest_role_on(db, &root, &holders)? == Some(Role::Admin) {
        return Ok(Some(Role::Admin));
    }
    Ok(role)
}

/// Whether a Share Link made on `root_id` shows `node_id` (ADR-0016): the
/// node is the root or beneath it, and no Subtree with its own Grants lies
/// between them, so the same node governs both. Never in a Personal Area.
fn shares(db: &Connection, root_id: &str, node_id: &str) -> rusqlite::Result<bool> {
    let within: bool = db.query_row(
        "WITH RECURSIVE upward (id, parent_id) AS (
             SELECT id, parent_id FROM nodes WHERE id = ?1
             UNION ALL
             SELECT nodes.id, nodes.parent_id FROM nodes JOIN upward ON nodes.id = upward.parent_id
         )
         SELECT EXISTS (SELECT 1 FROM upward WHERE id = ?2)",
        [node_id, root_id],
        |row| row.get(0),
    )?;
    if !within || personal_member_of(db, node_id)?.is_some() {
        return Ok(false);
    }
    Ok(governing_node(db, node_id)? == governing_node(db, root_id)?)
}

/// The node a Share Link reader reads through, as `readable_through` and the
/// tree ask: the one governing its link's root. Everything it governs
/// beneath the root is shown; what it governs elsewhere is not, which
/// whoever uses this leaves out themself. None for any other principal.
pub fn shared_through(db: &Connection, principal: &Principal) -> rusqlite::Result<Option<(String, String)>> {
    let Principal::ShareReader { root_id, .. } = principal else { return Ok(None) };
    if personal_member_of(db, root_id)?.is_some() {
        return Ok(None);
    }
    Ok(governing_node(db, root_id)?.map(|governing| (root_id.clone(), governing)))
}

/// The highest Role the Grants on a node itself give any of these holders.
fn highest_role_on(db: &Connection, node_id: &str, holders: &[String]) -> rusqlite::Result<Option<Role>> {
    let rank: Option<i64> = db.query_row(
        "SELECT MAX(CASE role WHEN 'read' THEN 1 WHEN 'write' THEN 2 WHEN 'admin' THEN 3 END)
         FROM grants WHERE node_id = ?1 AND holder IN (SELECT value FROM json_each(?2))",
        rusqlite::params![node_id, as_json(holders)?],
        |row| row.get(0),
    )?;
    Ok(rank.and_then(Role::from_rank))
}

fn as_json(holders: &[String]) -> rusqlite::Result<String> {
    serde_json::to_string(holders).map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))
}

/// The root of the Area a node, which exists, is in.
pub fn root_of_area_of(db: &Connection, node_id: &str) -> rusqlite::Result<String> {
    db.query_row(
        "SELECT root.id FROM nodes JOIN nodes AS root ON root.area_id = nodes.area_id AND root.parent_id IS NULL
         WHERE nodes.id = ?1",
        [node_id],
        |row| row.get(0),
    )
}

/// Whether a Page or Folder broke Inheritance and has its own Grants.
pub fn has_own_grants(db: &Connection, node_id: &str) -> rusqlite::Result<bool> {
    let own = db
        .query_row("SELECT own_grants FROM nodes WHERE id = ?1", [node_id], |row| row.get(0))
        .optional()?;
    Ok(own.unwrap_or(false))
}

/// Marks whether a Page or Folder has its own Grants. Taking them away also
/// drops the Grants it has and the Guest invitations to it.
pub fn set_own_grants(db: &Connection, node_id: &str, own: bool) -> rusqlite::Result<()> {
    if !own {
        db.execute("DELETE FROM grants WHERE node_id = ?1", [node_id])?;
        // A Guest invited to the Subtree would have been given a Grant it no
        // longer has, so the invitation lapses.
        db.execute("DELETE FROM guest_invitations WHERE node_id = ?1", [node_id])?;
    }
    db.execute("UPDATE nodes SET own_grants = ?1 WHERE id = ?2", rusqlite::params![own, node_id])?;
    Ok(())
}

/// Takes away the Grants a holder has on the Subtrees of an Area.
pub fn revoke_beneath(db: &Connection, area_id: &str, holder: &Holder) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM grants WHERE holder = ?2
           AND node_id IN (SELECT id FROM nodes WHERE area_id = ?1 AND parent_id IS NOT NULL)",
        rusqlite::params![area_id, holder.stored()],
    )?;
    Ok(())
}

/// Drops the own Grants of these nodes, which inherit again. Says whether
/// any had some.
pub fn drop_own_grants<'a>(db: &Connection, nodes: impl IntoIterator<Item = &'a String>) -> rusqlite::Result<bool> {
    let mut dropped = false;
    for node in nodes {
        if has_own_grants(db, node)? {
            set_own_grants(db, node, false)?;
            dropped = true;
        }
    }
    Ok(dropped)
}

/// The holders of the Admin Role on the root of the Area a node is in: the
/// Admins of the Area, who are Admin on every node of it.
pub fn area_admins_of(db: &Connection, node_id: &str) -> anyhow::Result<Vec<Holder>> {
    let root = root_of_area_of(db, node_id)?;
    Ok(grants_on(db, &root)?.into_iter().filter(|(_, role)| *role == Role::Admin).map(|(holder, _)| holder).collect())
}

/// The Member whose Personal Area the node is in, or `None` when it is in
/// another Area or does not exist.
pub fn personal_member_of(db: &Connection, node_id: &str) -> rusqlite::Result<Option<String>> {
    let owner = db
        .query_row(
            "SELECT areas.personal_member_id FROM nodes JOIN areas ON areas.id = nodes.area_id WHERE nodes.id = ?1",
            [node_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?;
    Ok(owner.flatten())
}

/// The node whose Grants apply to this one: the nearest at or above it that
/// broke Inheritance, or the root of its Area when none did. `None` when the
/// node does not exist.
///
/// It says nothing about the Trash, which `role_on` also refuses: a caller
/// deciding access with it leaves out what `in_trash` reports itself.
///
/// Search stores this with each Page, so breaking or restoring Inheritance,
/// and moving a Subtree, mark the Pages beneath as changed.
pub fn governing_node(db: &Connection, node_id: &str) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "WITH RECURSIVE upward (id, parent_id, depth) AS (
             SELECT id, parent_id, 0 FROM nodes WHERE id = ?1
             UNION ALL
             SELECT nodes.id, nodes.parent_id, upward.depth + 1
             FROM nodes JOIN upward ON nodes.id = upward.parent_id
         )
         SELECT upward.id FROM upward JOIN nodes ON nodes.id = upward.id
         WHERE upward.parent_id IS NULL OR nodes.own_grants
         ORDER BY depth LIMIT 1",
        [node_id],
        |row| row.get(0),
    )
    .optional()
}

/// The nodes whose Grants let the principal read: everything a node in this
/// list governs (see `governing_node`) is readable to them, and nothing else
/// is. A Member reads through the root of their Personal Area, and a
/// Workspace Admin through every node that governs any other Area's Pages.
/// A Token limited to chosen Areas reads through the nodes in those alone.
/// Like `governing_node`, it leaves the Trash to the caller (see `in_trash`).
pub fn readable_through(db: &Connection, principal: &Principal) -> rusqlite::Result<Vec<String>> {
    let nodes = owner_reads_through(db, principal)?;
    let Some(areas) = principal.token().and_then(|token| token.areas.as_ref()) else { return Ok(nodes) };
    let mut statement = db.prepare("SELECT area_id FROM nodes WHERE id = ?1")?;
    let mut within = Vec::new();
    for node in nodes {
        let area_id: String = statement.query_row([&node], |row| row.get(0))?;
        if areas.contains(&area_id) {
            within.push(node);
        }
    }
    Ok(within)
}

/// What `readable_through` gives the Member or Agent behind a principal,
/// whatever Token they act through.
fn owner_reads_through(db: &Connection, principal: &Principal) -> rusqlite::Result<Vec<String>> {
    let (holders, member_id) = match principal {
        Principal::Anonymous | Principal::Operator => return Ok(Vec::new()),
        // Like `owners_role_on`: every node that governs any Area's Pages,
        // but none of a Personal Area.
        Principal::PublicReader => {
            let mut statement = db.prepare(
                "SELECT nodes.id FROM nodes JOIN areas ON areas.id = nodes.area_id
                 WHERE (nodes.parent_id IS NULL OR nodes.own_grants)
                   AND areas.personal_member_id IS NULL",
            )?;
            return statement.query_map([], |row| row.get(0))?.collect();
        }
        Principal::Member { id, workspace_admin: true, .. } => {
            let mut statement = db.prepare(
                "SELECT nodes.id FROM nodes JOIN areas ON areas.id = nodes.area_id
                 WHERE (nodes.parent_id IS NULL OR nodes.own_grants)
                   AND (areas.personal_member_id IS NULL OR areas.personal_member_id = ?1)",
            )?;
            return statement.query_map([id], |row| row.get(0))?.collect();
        }
        // The node governing the link's root; search leaves out what it
        // governs outside the root (`ops::search`).
        Principal::ShareReader { .. } => {
            return Ok(shared_through(db, principal)?.map(|(_, governing)| governing).into_iter().collect());
        }
        Principal::Member { id, .. } => (holders_of(db, principal)?, Some(id)),
        Principal::Agent { .. } => (holders_of(db, principal)?, None),
    };
    // Every Role includes Read, so any Grant that applies to them will do.
    // An Admin of an Area also reads through every Subtree of it that has
    // its own Grants.
    let mut statement = db.prepare(
        "SELECT DISTINCT node_id FROM grants WHERE holder IN (SELECT value FROM json_each(?1))
         UNION
         SELECT nodes.id FROM nodes JOIN areas ON areas.id = nodes.area_id
         WHERE nodes.parent_id IS NULL AND areas.personal_member_id = ?2
         UNION
         SELECT nodes.id FROM nodes
         WHERE nodes.own_grants AND nodes.area_id IN (
             SELECT root.area_id FROM nodes AS root JOIN grants ON grants.node_id = root.id
             WHERE root.parent_id IS NULL AND grants.role = 'admin'
               AND grants.holder IN (SELECT value FROM json_each(?1))
         )",
    )?;
    let holders = as_json(&holders)?;
    let nodes = statement.query_map(rusqlite::params![holders, member_id], |row| row.get(0))?;
    nodes.collect()
}

/// Whether the principal is a Guest: a Member account of an outside person.
pub fn is_guest(db: &Connection, principal: &Principal) -> rusqlite::Result<bool> {
    let Principal::Member { id, .. } = principal else { return Ok(false) };
    is_guest_account(db, id)
}

/// Whether the Member account with this ID is a Guest's.
pub fn is_guest_account(db: &Connection, member_id: &str) -> rusqlite::Result<bool> {
    let guest = db
        .query_row("SELECT guest FROM members WHERE id = ?1", [member_id], |row| row.get(0))
        .optional()?;
    Ok(guest.unwrap_or(false))
}

/// The stored holders whose Grants apply to a principal: a Member's own,
/// those to all Members and those to each Group they are in now; a Guest's
/// own alone, or a standalone Agent's own alone. Every reader that decides
/// access asks here, so leaving a Group takes its access away at once.
fn holders_of(db: &Connection, principal: &Principal) -> rusqlite::Result<Vec<String>> {
    Ok(match principal {
        Principal::Anonymous | Principal::PublicReader | Principal::ShareReader { .. } | Principal::Operator => Vec::new(),
        Principal::Member { id, .. } if is_guest(db, principal)? => vec![Holder::Member(id.clone()).stored()],
        Principal::Member { id, .. } => {
            let mut holders = vec![Holder::Member(id.clone()).stored(), Holder::AllMembers.stored()];
            let mut statement = db.prepare_cached("SELECT group_id FROM group_members WHERE member_id = ?1")?;
            for group in statement.query_map([id], |row| row.get::<_, String>(0))? {
                holders.push(Holder::Group(group?).stored());
            }
            holders
        }
        Principal::Agent { id, .. } => vec![Holder::Agent(id.clone()).stored()],
    })
}
