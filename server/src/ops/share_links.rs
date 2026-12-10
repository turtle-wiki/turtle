//! Share Links: a public, unguessable address through which anyone reads an
//! Area or Subtree as it is now, without an account. Admins of the Area make,
//! change and revoke them here; `open` and `unlock` turn an address into a
//! `Principal::ShareReader`, through which the ordinary read operations show
//! the link's root and what is beneath it, without the Subtrees beneath with
//! Grants of their own (ADR-0016). `crate::share_reader` writes it as HTML.

use super::accounts::{self, digest, random_hex, Nothing};
use super::areas::{self, Area};
use super::permissions;
use super::tree::{self, Kind, PathEntry};
use super::versions::{self, Author};
use super::{attempts, Catalogue, Client, Core, OpError, OpResult, Principal};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "create_share_link",
        "Makes a Share Link: a public address through which anyone reads an Area, or a Page or Folder with what is beneath it, as it is now, without an account. It leaves out the Subtrees beneath with Grants of their own. Optionally with a label, a password and an expiry date. Needs the Admin Role on the whole Area; not in a Personal Area or a Demo.",
        create_share_link,
    );
    catalogue
        .add(
            "describe_sharing",
            "Lists the Share Links made on an Area, or on a Page or Folder, newest first, with the Subtrees beneath it that a Share Link leaves out because they have Grants of their own. Needs the Admin Role on the whole Area.",
            describe_sharing,
        )
        .changes = false;
    catalogue
        .add(
            "list_share_links",
            "Lists every Share Link of an Area, whatever it was made on, newest first. Needs the Admin Role on the whole Area.",
            list_share_links,
        )
        .changes = false;
    catalogue.add(
        "change_share_link",
        "Changes a Share Link's label and expiry date, which replace what it had (absent removes them), and its password, which is kept unless it is set or removed. Setting a later expiry date makes an expired link work again. Needs the Admin Role on the whole Area.",
        change_share_link,
    );
    catalogue.add(
        "revoke_share_link",
        "Revokes a Share Link for good: its address stops working and it leaves the list. Needs the Admin Role on the whole Area.",
        revoke_share_link,
    );
    catalogue.add(
        "set_share_links",
        "Turns Share Links on or off for the whole Workspace. While they are off, no Share Link works and none can be made; they are kept, and work again once turned on. Only a Workspace Admin may.",
        set_share_links,
    );
    catalogue
        .add(
            "get_share_links_switch",
            "Says whether Share Links are on for the whole Workspace, as set_share_links turned them. Only a Workspace Admin may ask.",
            get_share_links_switch,
        )
        .changes = false;
}

/// What a Share Link was made on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RootKind {
    Area,
    Page,
    Folder,
}

/// The Area, Page or Folder a Share Link shows, with what is beneath it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SharedRoot {
    pub kind: RootKind,
    /// The Area's ID, or the Page's or Folder's.
    pub id: String,
    /// The Area's name, or the Page's or Folder's title.
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ShareLink {
    pub id: String,
    /// The address to give out: Turtle's public address followed by
    /// `/s/` and the link's secret, or that path alone where Turtle does not
    /// know its public address.
    pub address: String,
    pub root: SharedRoot,
    /// Says what the link is for; empty when it has none.
    pub label: String,
    /// Whether a reader must enter a password first.
    pub has_password: bool,
    /// When it stops working, in seconds since the Unix epoch; None if never.
    pub expires_at: Option<i64>,
    /// Whether its expiry date has passed, so it no longer works.
    pub expired: bool,
    /// Seconds since the Unix epoch.
    pub created_at: i64,
    /// Who made it; None once they no longer exist. The link belongs to the
    /// Area and keeps working whatever becomes of them.
    pub created_by: Option<Author>,
}

/// The Share Links on one root.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Sharing {
    /// Newest first.
    pub links: Vec<ShareLink>,
    /// The Subtrees beneath the root with Grants of their own, which every
    /// Share Link on it leaves out, in the order of the tree.
    pub left_out: Vec<PathEntry>,
    /// Whether a Workspace Admin has turned Share Links off, so none works.
    pub turned_off: bool,
}

/// Every Share Link of an Area.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ShareLinks {
    /// Newest first.
    pub links: Vec<ShareLink>,
    /// Whether a Workspace Admin has turned Share Links off, so none works.
    pub turned_off: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct NewShareLink {
    pub area_id: String,
    /// The Page or Folder to share with what is beneath it; the whole Area if absent.
    #[serde(default)]
    pub entry_id: Option<String>,
    /// Says what the link is for, as the list shows it.
    #[serde(default)]
    pub label: Option<String>,
    /// A password a reader must enter first, of 10 to 1024 characters.
    #[serde(default)]
    pub password: Option<String>,
    /// When it stops working, in seconds since the Unix epoch; never if absent.
    #[serde(default)]
    pub expires_at: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SharedOn {
    pub area_id: String,
    /// The Page or Folder; the Area itself if absent.
    #[serde(default)]
    pub entry_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OfArea {
    pub area_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ChangedShareLink {
    pub id: String,
    /// Its label from now on; none if absent.
    #[serde(default)]
    pub label: Option<String>,
    /// When it stops working from now on, in seconds since the Unix epoch;
    /// never if absent.
    #[serde(default)]
    pub expires_at: Option<i64>,
    /// What becomes of its password; kept if absent.
    #[serde(default)]
    pub password: PasswordChange,
}

/// What becomes of a Share Link's password.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PasswordChange {
    #[default]
    Keep,
    Remove,
    /// A new password, of 10 to 1024 characters. Readers who entered the old
    /// one must enter this one.
    Set(String),
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ShareLinkId {
    pub id: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ShareLinksSwitch {
    /// Whether Share Links work.
    pub on: bool,
}

/// Long enough to say what a link is for, short enough for the list.
const MAX_LABEL_LENGTH: usize = 100;

/// What a reader is told of a link that is revoked, expired, turned off or
/// unknown alike, so the page tells none of them apart.
pub const NO_LONGER_WORKS: &str = "This link no longer works.";

/// What someone is told while a Workspace Admin has turned Share Links off.
const TURNED_OFF: &str = "A Workspace Admin has turned off Share Links in this Turtle.";

const NO_SUCH_LINK: &str = "There is no such Share Link.";

pub fn create_share_link(core: &Core, principal: &Principal, input: NewShareLink) -> OpResult<ShareLink> {
    areas::signed_in(principal)?;
    // Who it is credited to is looked up first: that takes the database too.
    let by = super::tokens::author_of(core, principal)?;
    let db = core.db();
    let area = administered(core, &db, principal, &input.area_id)?;
    let root_id = root_named(&db, principal, &area, input.entry_id.as_deref())?;
    let label = valid_label(input.label.as_deref())?;
    let password_hash = match input.password {
        Some(password) => {
            accounts::check_password_length(&password)?;
            Some(accounts::hash_password(&password)?)
        }
        None => None,
    };
    let expires_at = valid_expiry(core, input.expires_at)?;
    if !share_links_on(&db)? {
        return Err(OpError::NotPermitted(TURNED_OFF.into()));
    }
    let id = random_hex(16)?;
    // Far more than the 128 random bits nobody can guess.
    let secret = random_hex(32)?;
    let (member_id, agent_id, agent) = by.stored();
    db.execute(
        "INSERT INTO share_links (id, secret, root_id, label, password_hash, expires_at, created_at, member_id, agent_id, agent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        rusqlite::params![id, secret, root_id, label, password_hash, expires_at, core.now(), member_id, agent_id, agent],
    )?;
    Ok(link(core, &db, &id)?.into())
}

pub fn describe_sharing(core: &Core, principal: &Principal, input: SharedOn) -> OpResult<Sharing> {
    areas::signed_in(principal)?;
    let db = core.db();
    let area = administered(core, &db, principal, &input.area_id)?;
    let root_id = root_named(&db, principal, &area, input.entry_id.as_deref())?;
    let links = links_where(core, &db, "share_links.root_id = ?1", &root_id)?;
    let left_out = left_out_beneath(&db, &root_id)?;
    Ok(Sharing { links, left_out, turned_off: !share_links_on(&db)? }.into())
}

pub fn list_share_links(core: &Core, principal: &Principal, input: OfArea) -> OpResult<ShareLinks> {
    areas::signed_in(principal)?;
    let db = core.db();
    let area = administered(core, &db, principal, &input.area_id)?;
    let links = links_where(core, &db, "nodes.area_id = ?1", &area.id)?;
    Ok(ShareLinks { links, turned_off: !share_links_on(&db)? }.into())
}

pub fn change_share_link(core: &Core, principal: &Principal, input: ChangedShareLink) -> OpResult<ShareLink> {
    areas::signed_in(principal)?;
    let db = core.db();
    administered_link(core, &db, principal, &input.id)?;
    let label = valid_label(input.label.as_deref())?;
    // An expired link keeps the date it expired on while something else changes.
    let current: Option<i64> = db.query_row("SELECT expires_at FROM share_links WHERE id = ?1", [&input.id], |row| row.get(0))?;
    let expires_at = if input.expires_at == current { current } else { valid_expiry(core, input.expires_at)? };
    match input.password {
        PasswordChange::Keep => {}
        PasswordChange::Remove => {
            db.execute("UPDATE share_links SET password_hash = NULL WHERE id = ?1", [&input.id])?;
        }
        PasswordChange::Set(password) => {
            accounts::check_password_length(&password)?;
            let hash = accounts::hash_password(&password)?;
            db.execute("UPDATE share_links SET password_hash = ?1 WHERE id = ?2", [&hash, &input.id])?;
        }
    }
    db.execute(
        "UPDATE share_links SET label = ?1, expires_at = ?2 WHERE id = ?3",
        rusqlite::params![label, expires_at, input.id],
    )?;
    Ok(link(core, &db, &input.id)?.into())
}

pub fn revoke_share_link(core: &Core, principal: &Principal, input: ShareLinkId) -> OpResult<()> {
    areas::signed_in(principal)?;
    let db = core.db();
    administered_link(core, &db, principal, &input.id)?;
    db.execute("DELETE FROM share_links WHERE id = ?1", [&input.id])?;
    Ok(().into())
}

pub fn set_share_links(core: &Core, principal: &Principal, input: ShareLinksSwitch) -> OpResult<()> {
    super::require_workspace_admin(principal, "Only a Workspace Admin can turn Share Links on or off.")?;
    core.db().execute("UPDATE workspace_settings SET share_links = ?1", [input.on])?;
    Ok(().into())
}

pub fn get_share_links_switch(core: &Core, principal: &Principal, _: Nothing) -> OpResult<ShareLinksSwitch> {
    super::require_workspace_admin(principal, "Only a Workspace Admin can see whether Share Links are on.")?;
    Ok(ShareLinksSwitch { on: share_links_on(&core.db())? }.into())
}

/// Whether Share Links work in the Workspace: the one place that decides it.
fn share_links_on(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row("SELECT share_links FROM workspace_settings", [], |row| row.get(0))
}

/// The Area, when the principal may share it: Admin of the whole Area, not
/// only of a Subtree, in an Area that is not Personal, in a Turtle that is
/// no Demo. One they cannot read is not found.
fn administered(core: &Core, db: &Connection, principal: &Principal, area_id: &str) -> Result<Area, OpError> {
    if core.demo().is_some() {
        return Err(OpError::NotPermitted("A Demo has no Share Links.".into()));
    }
    let area = areas::readable_area(db, principal, area_id)?;
    if area.personal {
        return Err(OpError::NotPermitted(
            "A Personal Area cannot be shared. To share Pages, move them to another Area.".into(),
        ));
    }
    // Someone who reaches only Subtrees holds Read on the Area as a whole.
    if area.role < permissions::Role::Admin {
        return Err(OpError::NotPermitted("Only an Admin of this Area can share it.".into()));
    }
    Ok(area)
}

/// Checks that the principal may manage the Share Link: an Admin of its
/// Area. One of an Area they cannot read is not found.
fn administered_link(core: &Core, db: &Connection, principal: &Principal, id: &str) -> Result<(), OpError> {
    let area_id: Option<String> = db
        .query_row(
            "SELECT nodes.area_id FROM share_links JOIN nodes ON nodes.id = share_links.root_id WHERE share_links.id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    let area_id = area_id.ok_or_else(|| OpError::NotFound(NO_SUCH_LINK.into()))?;
    match administered(core, db, principal, &area_id) {
        Err(OpError::NotFound(_)) => Err(OpError::NotFound(NO_SUCH_LINK.into())),
        other => other.map(|_| ()),
    }
}

/// The node a Share Link of the Area is made on: the Page or Folder named,
/// or the Area's root.
fn root_named(db: &Connection, principal: &Principal, area: &Area, entry_id: Option<&str>) -> Result<String, OpError> {
    let Some(entry_id) = entry_id else { return tree::root_of(db, &area.id) };
    let found = tree::readable_entry(db, principal, entry_id, None)?;
    if found.area_id != area.id {
        return Err(OpError::NotFound("There is no such Page or Folder in this Area.".into()));
    }
    Ok(entry_id.to_string())
}

fn valid_label(label: Option<&str>) -> Result<String, OpError> {
    let label = label.unwrap_or_default().trim();
    if label.chars().count() > MAX_LABEL_LENGTH {
        return Err(OpError::InvalidInput(format!("Choose a label of at most {MAX_LABEL_LENGTH} characters.")));
    }
    Ok(label.to_string())
}

fn valid_expiry(core: &Core, expires_at: Option<i64>) -> Result<Option<i64>, OpError> {
    if expires_at.is_some_and(|at| at <= core.now()) {
        return Err(OpError::InvalidInput("Choose an expiry date in the future.".into()));
    }
    Ok(expires_at)
}

fn link(core: &Core, db: &Connection, id: &str) -> Result<ShareLink, OpError> {
    let found = links_where(core, db, "share_links.id = ?1", id)?;
    found.into_iter().next().ok_or_else(|| OpError::NotFound(NO_SUCH_LINK.into()))
}

/// The Share Links matching `condition`, which names `?1`, newest first.
fn links_where(core: &Core, db: &Connection, condition: &str, value: &str) -> Result<Vec<ShareLink>, OpError> {
    let mut statement = db.prepare(&format!(
        "SELECT share_links.id, share_links.secret, share_links.label, share_links.password_hash IS NOT NULL,
                share_links.expires_at, share_links.created_at,
                members.id, members.name, share_links.agent, agents.id, agents.name,
                nodes.id, nodes.kind, nodes.title, nodes.parent_id IS NULL, areas.id, areas.name
         FROM share_links JOIN nodes ON nodes.id = share_links.root_id
         JOIN areas ON areas.id = nodes.area_id
         LEFT JOIN members ON members.id = share_links.member_id
         LEFT JOIN agents ON agents.id = share_links.agent_id
         WHERE {condition}
         ORDER BY share_links.created_at DESC, share_links.rowid DESC"
    ))?;
    let now = core.now();
    let base = core.public_url().map(|url| url.as_str().to_string()).unwrap_or_default();
    let rows = statement.query_map([value], |row| {
        let expires_at: Option<i64> = row.get(4)?;
        let is_area: bool = row.get(14)?;
        let kind: String = row.get(12)?;
        let root = if is_area {
            SharedRoot { kind: RootKind::Area, id: row.get(15)?, title: row.get(16)? }
        } else {
            let kind = if kind == Kind::Folder.stored() { RootKind::Folder } else { RootKind::Page };
            SharedRoot { kind, id: row.get(11)?, title: row.get(13)? }
        };
        Ok(ShareLink {
            id: row.get(0)?,
            address: format!("{base}/s/{}", row.get::<_, String>(1)?),
            root,
            label: row.get(2)?,
            has_password: row.get(3)?,
            expires_at,
            expired: expires_at.is_some_and(|at| at <= now),
            created_at: row.get(5)?,
            created_by: versions::stored_author(row, 6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The topmost Subtrees beneath a node with Grants of their own, outside
/// the Trash, in the order of the tree: what a Share Link on it leaves out.
fn left_out_beneath(db: &Connection, root_id: &str) -> Result<Vec<PathEntry>, OpError> {
    let mut statement = db.prepare(
        "WITH RECURSIVE downward (id, kind, title, own_grants, path) AS (
             SELECT id, kind, title, 0, '' FROM nodes WHERE id = ?1
             UNION ALL
             SELECT nodes.id, nodes.kind, nodes.title, nodes.own_grants,
                    downward.path || printf('%020d', nodes.position + 10000000000) || nodes.id
             FROM nodes JOIN downward ON nodes.parent_id = downward.id
             WHERE NOT downward.own_grants
         )
         SELECT id, kind, title FROM downward WHERE own_grants ORDER BY path",
    )?;
    let rows = statement.query_map([root_id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?;
    let mut left_out = Vec::new();
    for row in rows {
        let (id, kind, title) = row?;
        if permissions::in_trash(db, &id)? {
            continue;
        }
        let kind = Kind::from_stored(&kind).ok_or_else(|| anyhow::anyhow!("node {id} has the unknown kind {kind}"))?;
        left_out.push(PathEntry { id, kind, title });
    }
    Ok(left_out)
}

/// Revokes the Share Links made on a node or beneath it, as when they leave
/// their Area: a link never shows another Area than the one it was made in.
pub(super) fn revoke_within(db: &Connection, node_id: &str) -> rusqlite::Result<()> {
    db.execute(
        "WITH RECURSIVE downward (id) AS (
             SELECT ?1
             UNION ALL
             SELECT nodes.id FROM nodes JOIN downward ON nodes.parent_id = downward.id
         )
         DELETE FROM share_links WHERE root_id IN (SELECT id FROM downward)",
        [node_id],
    )?;
    Ok(())
}

/// What an address of a Share Link gives whoever opens it.
#[derive(Debug, PartialEq, Eq)]
pub enum Opened {
    /// The link works: read as this.
    Reading(Principal),
    /// The link works once its password is entered, which `unlock` checks.
    Locked,
    /// The link is unknown, revoked, expired or turned off, or its root is
    /// in the Trash: "This link no longer works."
    Closed,
}

/// Opens a Share Link by the secret in its address. `unlocked` is what the
/// browser keeps for the link with this ID since its password was entered
/// there, if anything; it unlocks the link until the password changes.
pub fn open(core: &Core, secret: &str, unlocked: impl Fn(&str) -> Option<String>) -> Result<Opened, OpError> {
    let db = core.db();
    let Some(found) = working(core, &db, secret)? else { return Ok(Opened::Closed) };
    if let Some(hash) = &found.password_hash {
        if unlocked(&found.id).as_deref() != Some(proof(secret, hash).as_str()) {
            return Ok(Opened::Locked);
        }
    }
    Ok(Opened::Reading(Principal::ShareReader { link_id: found.id, root_id: found.root_id }))
}

/// A Share Link once its password was entered: what the browser keeps for
/// it, under its ID; nothing for a link without a password.
#[derive(Debug, PartialEq, Eq)]
pub struct Unlocked {
    pub link_id: String,
    pub proof: Option<String>,
}

/// Checks the password of a Share Link entered from `client`. Wrong
/// passwords are counted per link and client, which is refused for a while
/// after too many; a link that does not work is not found.
pub fn unlock(core: &Core, client: Client, secret: &str, password: &str) -> Result<Unlocked, OpError> {
    let found = working(core, &core.db(), secret)?.ok_or_else(|| OpError::NotFound(NO_LONGER_WORKS.into()))?;
    let Some(hash) = found.password_hash else {
        return Ok(Unlocked { proof: None, link_id: found.id });
    };
    let attempt = attempts::begin_unlocking(core, client, &found.id)?;
    if !accounts::verify_password(password, &hash)? {
        return Err(OpError::NotPermitted("This password is not right. Try again.".into()));
    }
    attempt.succeeded();
    Ok(Unlocked { proof: Some(proof(secret, &hash)), link_id: found.id })
}

/// What a browser keeps once a link's password was entered: it stands for
/// the secret and the password together, and changes with the password.
fn proof(secret: &str, password_hash: &str) -> String {
    digest(&format!("{secret} {password_hash}"))
}

struct Working {
    id: String,
    root_id: String,
    password_hash: Option<String>,
}

/// The Share Link with this secret, if it works now.
fn working(core: &Core, db: &Connection, secret: &str) -> Result<Option<Working>, OpError> {
    if core.demo().is_some() || !share_links_on(db)? {
        return Ok(None);
    }
    let found = db
        .query_row(
            "SELECT id, root_id, password_hash, expires_at FROM share_links WHERE secret = ?1",
            [secret],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, Option<i64>>(3)?)),
        )
        .optional()?;
    let Some((id, root_id, password_hash, expires_at)) = found else { return Ok(None) };
    if expires_at.is_some_and(|at| at <= core.now()) {
        return Ok(None);
    }
    // A root in the Trash stops its links until it is restored.
    let reader = Principal::ShareReader { link_id: id.clone(), root_id: root_id.clone() };
    if permissions::role_on(db, &reader, &root_id)?.is_none() {
        return Ok(None);
    }
    Ok(Some(Working { id, root_id, password_hash }))
}

/// What a Share Link shows as a whole: its title, its Area, and the tree
/// from its root down.
#[derive(Debug, PartialEq, Eq)]
pub struct SharedSite {
    /// The Area's name, or the Page's or Folder's title.
    pub title: String,
    pub area: Area,
    /// The Page the link was made on, which its address opens; None for an
    /// Area or Folder, which open as the list of what is beneath.
    pub root_page: Option<String>,
    /// The Area's top, or the Page or Folder itself, with what is beneath.
    pub entries: Vec<tree::Entry>,
    /// Whether the link has a password, so that what it shows cannot be
    /// read at its addresses without that password.
    pub password: bool,
}

impl SharedSite {
    /// The Page or Folder the link was made on; None for an Area.
    pub fn root_entry(&self) -> Option<&tree::Entry> {
        if self.area.partial { self.entries.first() } else { None }
    }
}

/// A Page as a Share Link shows it.
#[derive(Debug, PartialEq, Eq)]
pub struct SharedPage {
    pub id: String,
    pub title: String,
    /// Its content as Markdown: a Page link to a Page outside the link shows
    /// no title, and a Mention the person's name.
    pub markdown: String,
}

/// The tree a Share Link shows, read through it.
pub fn site(core: &Core, reader: &Principal) -> Result<SharedSite, OpError> {
    let listed = areas::list_areas(core, reader, Nothing {})?.output.areas;
    let area = listed.into_iter().next().ok_or_else(|| OpError::NotFound(NO_LONGER_WORKS.into()))?;
    let entries = tree::get_tree(core, reader, tree::TreeOfArea { area_id: area.id.clone() })?.output.entries;
    let (title, root_page) = match (area.partial, entries.first()) {
        (true, Some(root)) => (root.title.clone(), (root.kind == Kind::Page).then(|| root.id.clone())),
        _ => (area.name.clone(), None),
    };
    let password = match reader {
        Principal::ShareReader { link_id, .. } => core.db().query_row(
            "SELECT password_hash IS NOT NULL FROM share_links WHERE id = ?1",
            [link_id],
            |row| row.get(0),
        )?,
        _ => false,
    };
    Ok(SharedSite { title, area, root_page, entries, password })
}

/// A Page read through a Share Link; one it does not show is not found.
pub fn page(core: &Core, reader: &Principal, page_id: &str) -> Result<SharedPage, OpError> {
    let page = tree::get_page(core, reader, tree::PageId { id: page_id.to_string() })?.output;
    let blocks = core.live().content(&page.id)?;
    let markdown = super::links::readable_markdown_for(core, reader, &blocks)?;
    Ok(SharedPage { id: page.id, title: page.title, markdown })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::permissions::Role;
    use crate::ops::testing::{fresh, give_role, member, personal_area, TestCore};
    use crate::ops::tree::{create_folder, create_page, get_page, get_tree, Entry, NewEntry, NewPage, PageId, TreeOfArea};

    /// An Area of Grace's with a Folder "Guides" holding the Page "Install"
    /// and a Folder "HR" with Grants of its own holding "Salaries", beside
    /// the Page "Welcome" at its top.
    struct Handbook {
        grace: Principal,
        area: String,
        guides: String,
        install: String,
        hr: String,
        salaries: String,
        welcome: String,
    }

    fn handbook(core: &Core) -> Handbook {
        let grace = member(core, "Grace", false);
        let area = create_area(core, &grace, NewArea { name: "Handbook".into() }).unwrap().output.id;
        let entry = |parent: Option<&str>, title: &str| NewEntry { area_id: area.clone(), parent_id: parent.map(Into::into), title: title.into() };
        let page = |parent: Option<&str>, title: &str, markdown: &str| {
            create_page(core, &grace, NewPage::with_markdown(entry(parent, title), Some(markdown.into()))).unwrap().output.id
        };
        let welcome = page(None, "Welcome", "Hello.");
        let guides = create_folder(core, &grace, entry(None, "Guides")).unwrap().output.id;
        let install = page(Some(&guides), "Install", "Run the binary.");
        let hr = create_folder(core, &grace, entry(Some(&guides), "HR")).unwrap().output.id;
        let salaries = page(Some(&hr), "Salaries", "Run the numbers.");
        crate::ops::grants::break_inheritance(core, &grace, crate::ops::grants::InheritanceOf { entry_id: hr.clone() }).unwrap();
        Handbook { grace, area, guides, install, hr, salaries, welcome }
    }

    fn share(core: &Core, by: &Principal, area: &str, entry: Option<&str>) -> Result<ShareLink, OpError> {
        let input = NewShareLink { area_id: area.into(), entry_id: entry.map(Into::into), label: None, password: None, expires_at: None };
        create_share_link(core, by, input).map(|reply| reply.output)
    }

    fn secret_of(link: &ShareLink) -> String {
        link.address.rsplit('/').next().unwrap().to_string()
    }

    fn reader(core: &Core, link: &ShareLink) -> Principal {
        match open(core, &secret_of(link), |_| None).unwrap() {
            Opened::Reading(reader) => reader,
            other => panic!("the link does not work: {other:?}"),
        }
    }

    fn outline(core: &Core, reader: &Principal, area: &str) -> Vec<String> {
        fn walk(entries: &[Entry], depth: usize, out: &mut Vec<String>) {
            for entry in entries {
                out.push(format!("{}{}", "  ".repeat(depth), entry.title));
                walk(&entry.children, depth + 1, out);
            }
        }
        let tree = get_tree(core, reader, TreeOfArea { area_id: area.into() }).unwrap().output;
        let mut out = Vec::new();
        walk(&tree.entries, 0, &mut out);
        out
    }

    #[test]
    fn an_admin_of_the_area_shares_it_or_a_folder_or_a_page_and_nobody_else_can() {
        let core = fresh();
        let h = handbook(&core);
        for entry in [None, Some(&h.guides), Some(&h.install)] {
            share(&core, &h.grace, &h.area, entry.map(String::as_str)).unwrap();
        }
        for role in [Role::Read, Role::Write] {
            let other = member(&core, &format!("{role:?}"), false);
            give_role(&core, &h.area, &other, role);
            assert_eq!(share(&core, &other, &h.area, None).unwrap_err().kind(), "not_permitted");
        }
        // An Admin of the HR Folder alone shares nothing, not even it.
        let ken = member(&core, "Ken", false);
        let holder = crate::ops::grants::GrantHolder::Member { member_id: "member-ken".into() };
        crate::ops::grants::set_grant(&core, &h.grace, crate::ops::grants::SetGrant { area_id: h.area.clone(), entry_id: Some(h.hr.clone()), holder, role: Role::Admin }).unwrap();
        assert_eq!(share(&core, &ken, &h.area, Some(&h.hr)).unwrap_err().kind(), "not_permitted");
        // A Member without a Role learns nothing of the Area.
        let linus = member(&core, "Linus", false);
        assert_eq!(share(&core, &linus, &h.area, None).unwrap_err().kind(), "not_found");
    }

    #[test]
    fn a_personal_area_and_a_demo_have_no_share_links() {
        let mut core = fresh();
        let grace = member(&core, "Grace", false);
        let personal = personal_area(&core, &grace);
        assert_eq!(share(&core, &grace, &personal, None).unwrap_err().kind(), "not_permitted");
        let area = create_area(&core, &grace, NewArea { name: "Handbook".into() }).unwrap().output.id;
        core.core.set_demo(Some(crate::demo::DemoSettings { email: "demo@example.org".into(), password: "demo".into(), resets_every_hours: None }));
        assert_eq!(share(&core, &grace, &area, None).unwrap_err().kind(), "not_permitted");
    }

    #[test]
    fn a_link_lists_with_its_root_label_password_expiry_and_maker_and_names_what_it_leaves_out() {
        let core = fresh();
        let h = handbook(&core);
        let input = NewShareLink {
            area_id: h.area.clone(),
            entry_id: Some(h.guides.clone()),
            label: Some("  For the auditors ".into()),
            password: Some("correct horse".into()),
            expires_at: Some(core.now() + 3600),
        };
        let made = create_share_link(&core, &h.grace, input).unwrap().output;
        core.advance(10);
        let on_area = share(&core, &h.grace, &h.area, None).unwrap();

        assert_eq!(made.root, SharedRoot { kind: RootKind::Folder, id: h.guides.clone(), title: "Guides".into() });
        assert_eq!((made.label.as_str(), made.has_password, made.expires_at, made.expired), ("For the auditors", true, Some(1_700_003_600), false));
        assert!(matches!(&made.created_by, Some(Author::Member { name, .. }) if name == "Grace"));
        let secret = secret_of(&made);
        assert!(made.address.starts_with("/s/") && secret.len() >= 32, "{}", made.address);

        let sharing = describe_sharing(&core, &h.grace, SharedOn { area_id: h.area.clone(), entry_id: Some(h.guides.clone()) }).unwrap().output;
        assert_eq!(sharing.links, std::slice::from_ref(&made));
        assert_eq!(sharing.left_out.iter().map(|entry| entry.title.as_str()).collect::<Vec<_>>(), ["HR"]);
        assert!(!sharing.turned_off);
        let listed = list_share_links(&core, &h.grace, OfArea { area_id: h.area.clone() }).unwrap().output;
        assert_eq!(listed.links.iter().map(|link| link.root.kind).collect::<Vec<_>>(), [RootKind::Area, RootKind::Folder]);
        assert_eq!(listed.links[0].id, on_area.id);
    }

    #[test]
    fn a_link_shows_its_root_live_without_subtrees_with_their_own_grants() {
        let core = fresh();
        let h = handbook(&core);
        let on_area = reader(&core, &share(&core, &h.grace, &h.area, None).unwrap());
        assert_eq!(outline(&core, &on_area, &h.area), ["Welcome", "Guides", "  Install"]);

        let on_guides = reader(&core, &share(&core, &h.grace, &h.area, Some(&h.guides)).unwrap());
        assert_eq!(outline(&core, &on_guides, &h.area), ["Guides", "  Install"]);
        let page = |reader: &Principal, id: &str| get_page(&core, reader, PageId { id: id.into() }).map(|reply| reply.output.title);
        assert_eq!(page(&on_guides, &h.install).unwrap(), "Install");
        for hidden in [&h.welcome, &h.salaries] {
            assert_eq!(page(&on_guides, hidden).unwrap_err().kind(), "not_found");
        }

        // A link on the Subtree with its own Grants shows it.
        let on_hr = reader(&core, &share(&core, &h.grace, &h.area, Some(&h.hr)).unwrap());
        assert_eq!(outline(&core, &on_hr, &h.area), ["HR", "  Salaries"]);
        assert_eq!(page(&on_hr, &h.install).unwrap_err().kind(), "not_found");

        // Restoring Inheritance puts it back into the link above.
        crate::ops::grants::restore_inheritance(&core, &h.grace, crate::ops::grants::InheritanceOf { entry_id: h.hr.clone() }).unwrap();
        assert_eq!(outline(&core, &on_guides, &h.area), ["Guides", "  Install", "  HR", "    Salaries"]);
    }

    #[test]
    fn a_reader_reaches_only_the_area_of_the_link_and_does_nothing_but_read() {
        let core = fresh();
        let h = handbook(&core);
        let other = create_area(&core, &h.grace, NewArea { name: "Sales".into() }).unwrap().output.id;
        let on_guides = reader(&core, &share(&core, &h.grace, &h.area, Some(&h.guides)).unwrap());
        let listed = areas::list_areas(&core, &on_guides, Nothing {}).unwrap().output.areas;
        assert_eq!(listed.iter().map(|area| (area.name.as_str(), area.role, area.partial)).collect::<Vec<_>>(), [("Handbook", Role::Read, true)]);
        assert_eq!(get_tree(&core, &on_guides, TreeOfArea { area_id: other }).unwrap_err().kind(), "not_found");
        let entry = NewEntry { area_id: h.area.clone(), parent_id: Some(h.guides.clone()), title: "New".into() };
        assert_eq!(create_page(&core, &on_guides, entry.into()).unwrap_err().kind(), "not_permitted");
        let tags = crate::ops::tags::list_tags(&core, &on_guides, Nothing {}).unwrap_err();
        assert_eq!(tags.kind(), "not_permitted");
    }

    #[test]
    fn search_through_a_link_finds_exactly_what_it_shows() {
        let core = fresh();
        let h = handbook(&core);
        let on_guides = reader(&core, &share(&core, &h.grace, &h.area, Some(&h.guides)).unwrap());
        core.catch_up_search().unwrap();
        let found = |query: &str| {
            let input = crate::ops::search::SearchQuery { query: query.into(), area_id: None, limit: None };
            let results = crate::ops::search::search(&core, &on_guides, input).unwrap().output.results;
            results.into_iter().map(|result| result.title).collect::<Vec<_>>()
        };
        assert_eq!(found("install"), ["Install"]);
        // Outside the root, and in the Subtree with its own Grants beneath it.
        assert!(found("welcome").is_empty());
        assert!(found("salaries").is_empty());
    }

    #[test]
    fn a_pdf_export_through_a_link_holds_what_it_shows() {
        let core = fresh();
        let h = handbook(&core);
        let on_guides = reader(&core, &share(&core, &h.grace, &h.area, Some(&h.guides)).unwrap());
        let (_, entries) = super::super::export::readable_subtree(&core.db(), &on_guides, &h.area, None).unwrap();
        let titles: Vec<_> = entries.iter().map(|entry| (entry.title.clone(), entry.children.len())).collect();
        assert_eq!(titles, [("Guides".to_string(), 1)]);
        let input = crate::ops::pdf_export::ToExportPdf { area_id: h.area.clone(), entry_id: None, subtitle: None, pdf_style_id: None, include_subpages: None };
        assert!(crate::ops::pdf_export::export_pdf(&core, &on_guides, input).is_ok());
    }

    #[test]
    fn page_links_and_attachments_outside_the_link_are_out_of_reach() {
        let core = fresh();
        let h = handbook(&core);
        let replaced = format!("See [](turtle:{}) and [](turtle:{}).", h.salaries, h.welcome);
        crate::ops::content::replace_page(&core, &h.grace, crate::ops::content::NewContent { page_id: h.install.clone(), markdown: replaced }).unwrap();
        let attach = |page: &str| {
            let input = crate::ops::attachments::NewAttachment { page_id: page.into(), name: "a.txt".into(), content: "aGVsbG8=".into() };
            crate::ops::attachments::attach_file(&core, &h.grace, input).unwrap().output.id
        };
        let inside = attach(&h.install);
        let outside = attach(&h.salaries);
        let on_guides = reader(&core, &share(&core, &h.grace, &h.area, Some(&h.guides)).unwrap());

        let markdown = crate::ops::links::markdown_for(&core, &on_guides, &core.live().content(&h.install).unwrap()).unwrap();
        assert_eq!(markdown, format!("See [No access](turtle:{}) and [No access](turtle:{}).\n", h.salaries, h.welcome));
        assert!(crate::ops::attachments::open_attachment(&core, &on_guides, &inside).is_ok());
        assert_eq!(crate::ops::attachments::open_attachment(&core, &on_guides, &outside).unwrap_err().kind(), "not_found");
    }

    #[test]
    fn a_link_stops_while_its_root_is_in_the_trash_and_goes_when_it_is_deleted_for_good() {
        let core = fresh();
        let h = handbook(&core);
        let link = share(&core, &h.grace, &h.area, Some(&h.guides)).unwrap();
        let entry = crate::ops::trash::EntryId { id: h.guides.clone() };
        crate::ops::trash::move_to_trash(&core, &h.grace, entry).unwrap();
        assert_eq!(open(&core, &secret_of(&link), |_| None).unwrap(), Opened::Closed);
        crate::ops::trash::restore_from_trash(&core, &h.grace, crate::ops::trash::EntryId { id: h.guides.clone() }).unwrap();
        reader(&core, &link);

        crate::ops::trash::move_to_trash(&core, &h.grace, crate::ops::trash::EntryId { id: h.guides.clone() }).unwrap();
        crate::ops::trash::delete_from_trash(&core, &h.grace, crate::ops::trash::EntryId { id: h.guides.clone() }).unwrap();
        let listed = list_share_links(&core, &h.grace, OfArea { area_id: h.area.clone() }).unwrap().output;
        assert!(listed.links.is_empty());
    }

    #[test]
    fn a_link_follows_its_root_within_the_area_and_is_revoked_when_it_leaves() {
        use crate::ops::moves::{move_entry, MoveEntry, Place};
        let core = fresh();
        let h = handbook(&core);
        let sales = create_area(&core, &h.grace, NewArea { name: "Sales".into() }).unwrap().output.id;
        let moving = |id: &str, area: &str, parent: Option<&str>| {
            let to = Place { area_id: area.into(), parent_id: parent.map(Into::into), before_id: None };
            move_entry(&core, &h.grace, MoveEntry { id: id.into(), to }).unwrap();
        };
        let on_guides = share(&core, &h.grace, &h.area, Some(&h.guides)).unwrap();
        let on_install = share(&core, &h.grace, &h.area, Some(&h.install)).unwrap();
        let on_area = share(&core, &h.grace, &h.area, None).unwrap();

        // A Page moved out of the root is no longer shown; one moved in is.
        moving(&h.install, &h.area, None);
        moving(&h.welcome, &h.area, Some(&h.guides));
        assert_eq!(outline(&core, &reader(&core, &on_guides), &h.area), ["Guides", "  Welcome"]);
        // A root moved within its Area keeps its links.
        moving(&h.guides, &h.area, Some(&h.install));
        reader(&core, &on_guides);

        // Moving it to another Area revokes the links made on it and beneath it.
        moving(&h.install, &sales, None);
        let listed = list_share_links(&core, &h.grace, OfArea { area_id: h.area.clone() }).unwrap().output;
        assert_eq!(listed.links.iter().map(|link| link.id.as_str()).collect::<Vec<_>>(), [on_area.id.as_str()]);
        assert_eq!(open(&core, &secret_of(&on_install), |_| None).unwrap(), Opened::Closed);
        assert_eq!(open(&core, &secret_of(&on_guides), |_| None).unwrap(), Opened::Closed);
    }

    fn changed(id: &str, expires_at: Option<i64>, password: PasswordChange) -> ChangedShareLink {
        ChangedShareLink { id: id.into(), label: Some("Renamed".into()), expires_at, password }
    }

    #[test]
    fn an_expired_link_no_longer_works_stays_listed_and_works_again_once_extended() {
        let core = fresh();
        let h = handbook(&core);
        let input = NewShareLink { area_id: h.area.clone(), entry_id: None, label: None, password: None, expires_at: Some(core.now() + 60) };
        let link = create_share_link(&core, &h.grace, input).unwrap().output;
        core.advance(60);
        assert_eq!(open(&core, &secret_of(&link), |_| None).unwrap(), Opened::Closed);
        let listed = list_share_links(&core, &h.grace, OfArea { area_id: h.area.clone() }).unwrap().output;
        assert!(listed.links[0].expired);

        let past = change_share_link(&core, &h.grace, changed(&link.id, Some(core.now() - 1), PasswordChange::Keep));
        assert_eq!(past.unwrap_err().kind(), "invalid_input");
        // Renamed with its expiry date as it was, it stays expired.
        let kept = change_share_link(&core, &h.grace, changed(&link.id, link.expires_at, PasswordChange::Keep)).unwrap().output;
        assert!(kept.expired);
        let extended = change_share_link(&core, &h.grace, changed(&link.id, Some(core.now() + 60), PasswordChange::Keep)).unwrap().output;
        assert_eq!((extended.label.as_str(), extended.expired), ("Renamed", false));
        reader(&core, &link);
    }

    #[test]
    fn a_revoked_link_no_longer_works_and_leaves_the_list_and_any_admin_of_the_area_revokes_it() {
        let core = fresh();
        let h = handbook(&core);
        let link = share(&core, &h.grace, &h.area, None).unwrap();
        let reader_only = member(&core, "Ken", false);
        give_role(&core, &h.area, &reader_only, Role::Read);
        let refused = revoke_share_link(&core, &reader_only, ShareLinkId { id: link.id.clone() }).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        let linus = member(&core, "Linus", false);
        assert_eq!(revoke_share_link(&core, &linus, ShareLinkId { id: link.id.clone() }).unwrap_err().kind(), "not_found");

        // The link belongs to the Area: another Admin revokes it, after its maker lost Admin.
        let ada = member(&core, "Ada", false);
        give_role(&core, &h.area, &ada, Role::Admin);
        crate::ops::testing::take_role(&core, &h.area, &h.grace);
        reader(&core, &link);
        revoke_share_link(&core, &ada, ShareLinkId { id: link.id.clone() }).unwrap();

        assert_eq!(open(&core, &secret_of(&link), |_| None).unwrap(), Opened::Closed);
        assert!(list_share_links(&core, &ada, OfArea { area_id: h.area.clone() }).unwrap().output.links.is_empty());
    }

    #[test]
    fn a_workspace_admin_turns_share_links_off_which_keeps_them_and_on_again() {
        let core = fresh();
        let h = handbook(&core);
        let ada = member(&core, "Ada", true);
        let link = share(&core, &h.grace, &h.area, None).unwrap();
        let refused = set_share_links(&core, &h.grace, ShareLinksSwitch { on: false }).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");

        set_share_links(&core, &ada, ShareLinksSwitch { on: false }).unwrap();
        assert_eq!(open(&core, &secret_of(&link), |_| None).unwrap(), Opened::Closed);
        let listed = list_share_links(&core, &h.grace, OfArea { area_id: h.area.clone() }).unwrap().output;
        assert!(listed.turned_off && listed.links.len() == 1);
        assert_eq!(share(&core, &h.grace, &h.area, None).unwrap_err().kind(), "not_permitted");

        set_share_links(&core, &ada, ShareLinksSwitch { on: true }).unwrap();
        reader(&core, &link);
    }

    #[test]
    fn a_workspace_admin_who_administers_no_area_reads_whether_share_links_are_on() {
        let core = fresh();
        let h = handbook(&core);
        let ada = member(&core, "Ada", true);
        assert!(get_share_links_switch(&core, &ada, Nothing {}).unwrap().output.on);
        let refused = get_share_links_switch(&core, &h.grace, Nothing {}).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");

        set_share_links(&core, &ada, ShareLinksSwitch { on: false }).unwrap();
        assert!(!get_share_links_switch(&core, &ada, Nothing {}).unwrap().output.on);
    }

    fn client(last: u8) -> Client {
        Some(std::net::IpAddr::from([192, 0, 2, last]))
    }

    #[test]
    fn a_password_unlocks_a_link_in_a_browser_until_it_changes() {
        let core = fresh();
        let h = handbook(&core);
        let input = NewShareLink { area_id: h.area.clone(), entry_id: None, label: None, password: Some("correct horse".into()), expires_at: None };
        let link = create_share_link(&core, &h.grace, input).unwrap().output;
        let secret = secret_of(&link);
        assert_eq!(open(&core, &secret, |_| None).unwrap(), Opened::Locked);
        assert_eq!(unlock(&core, client(1), &secret, "wrong horse").unwrap_err().kind(), "not_permitted");

        let unlocked = unlock(&core, client(1), &secret, "correct horse").unwrap();
        assert_eq!(unlocked.link_id, link.id);
        let kept = |id: &str| if id == unlocked.link_id { unlocked.proof.clone() } else { None };
        assert!(matches!(open(&core, &secret, kept).unwrap(), Opened::Reading(_)));

        change_share_link(&core, &h.grace, changed(&link.id, None, PasswordChange::Set("battery staple".into()))).unwrap();
        assert_eq!(open(&core, &secret, kept).unwrap(), Opened::Locked);
        change_share_link(&core, &h.grace, changed(&link.id, None, PasswordChange::Remove)).unwrap();
        assert!(matches!(open(&core, &secret, |_| None).unwrap(), Opened::Reading(_)));
    }

    #[test]
    fn a_share_link_may_have_a_common_password_since_it_protects_no_account() {
        let core = fresh();
        let h = handbook(&core);
        let common = "q1w2e3r4t5y6";
        let input = NewShareLink { area_id: h.area.clone(), entry_id: None, label: None, password: Some(common.into()), expires_at: None };
        let link = create_share_link(&core, &h.grace, input).unwrap().output;
        change_share_link(&core, &h.grace, changed(&link.id, None, PasswordChange::Set(common.into()))).unwrap();
        unlock(&core, client(1), &secret_of(&link), common).unwrap();
    }

    #[test]
    fn wrong_passwords_are_refused_for_a_while_without_keeping_anyone_else_out() {
        let core: TestCore = fresh();
        let h = handbook(&core);
        let input = NewShareLink { area_id: h.area.clone(), entry_id: None, label: None, password: Some("correct horse".into()), expires_at: None };
        let secret = secret_of(&create_share_link(&core, &h.grace, input).unwrap().output);
        for _ in 0..5 {
            assert_eq!(unlock(&core, client(1), &secret, "wrong horse").unwrap_err().message(), "This password is not right. Try again.");
        }
        let refused = unlock(&core, client(1), &secret, "correct horse").unwrap_err();
        assert!(refused.message().starts_with("Too many attempts failed."), "{}", refused.message());
        unlock(&core, client(2), &secret, "correct horse").unwrap();
        core.advance(15 * 60);
        unlock(&core, client(1), &secret, "correct horse").unwrap();
    }
}
