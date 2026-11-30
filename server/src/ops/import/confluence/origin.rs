//! Where in Confluence each Page an import created came from, kept so a
//! later import can point its links to those pages at the Pages.
//!
//! An export names the target of a link by space key and title, or by page
//! ID in a web address, and holds one space. So a link out of the space can
//! only be followed if Turtle remembers which Page came from which page.
//! That is kept in the store, apart from the Page's content, for as long as
//! the Page exists, whatever it is renamed or moved to.

use crate::ops::permissions;
use crate::ops::{Core, OpError, Principal};
use std::collections::HashMap;

/// A page as Confluence knows it within its space.
pub(super) struct Origin {
    /// The page's ID in Confluence.
    pub page_id: String,
    /// The page's title in Confluence.
    pub title: String,
}

/// Records that the Page `node_id`, created by the import, came from this
/// page of the space with this key.
pub(super) fn record(core: &Core, import_id: &str, node_id: &str, space_key: &str, origin: &Origin) -> Result<(), OpError> {
    core.db().execute(
        "INSERT INTO confluence_origins (node_id, import_id, imported_at, space_key, title, page_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![node_id, import_id, core.now(), space_key, origin.title, origin.page_id],
    )?;
    Ok(())
}

/// The Pages that earlier imports from Confluence created, as far as a link
/// in a later import may point at them.
#[derive(Debug, Default)]
pub(super) struct Earlier {
    /// The ID of the Page, by the space key and title of the page it came from.
    pub by_title: HashMap<(String, String), String>,
    /// The Page that came from the page with this ID in Confluence.
    pub by_page_id: HashMap<String, EarlierPage>,
}

/// A Page an earlier import created, with the page it came from.
#[derive(Debug)]
pub(super) struct EarlierPage {
    /// The Page's ID in Turtle.
    pub page_id: String,
    /// The key of the space it came from.
    pub space_key: String,
    /// The title it had in Confluence.
    pub title: String,
}

/// The Pages of earlier imports that `principal` may read. What is in the
/// Trash or came from an import that was undone is left out, and where
/// several Pages came from one page, the one imported last stands for it.
pub(super) fn earlier(core: &Core, principal: &Principal) -> Result<Earlier, OpError> {
    let db = core.db();
    let mut statement = db.prepare(
        "SELECT origins.node_id, origins.space_key, origins.title, origins.page_id
         FROM confluence_origins AS origins
         LEFT JOIN imports ON imports.id = origins.import_id
         WHERE imports.undone_at IS NULL
         ORDER BY origins.imported_at DESC, origins.rowid DESC",
    )?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut earlier = Earlier::default();
    for (node_id, space_key, title, page_id) in rows {
        let titled = (space_key, title);
        // A later import already stands for this page.
        if earlier.by_title.contains_key(&titled) && earlier.by_page_id.contains_key(&page_id) {
            continue;
        }
        // Reading is decided where it always is, which leaves out the Trash too.
        if permissions::role_on(&db, principal, &node_id)?.is_none() {
            continue;
        }
        earlier.by_page_id.entry(page_id).or_insert_with(|| EarlierPage { page_id: node_id.clone(), space_key: titled.0.clone(), title: titled.1.clone() });
        earlier.by_title.entry(titled).or_insert(node_id);
    }
    Ok(earlier)
}
