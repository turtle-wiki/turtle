//! Pointing the links that earlier imports from Confluence kept to the pages
//! of a space at the Pages a later import of that space created.
//!
//! An import can only make a Page link to a page that is already in Turtle.
//! A link to a page of a space not imported yet leads to Confluence, when
//! the importer gave Confluence's address, as
//! `<address>/pages/viewpage.action?spaceKey=<KEY>&title=<Title>`. Once
//! that space is imported, such links in the Pages earlier imports created
//! become Page links, so spaces that link to each other end up linked
//! whichever comes first.

use super::super::{Problem, Step};
use crate::model::{Block, Inline};
use crate::ops::{permissions, Core, OpError, Principal};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::HashMap;

/// What became of the links that earlier imports from Confluence kept to
/// the pages of the space imported.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LinkedEarlier {
    /// How many links in Pages of earlier imports, which led to these pages
    /// in Confluence, are now Page links to the Pages they became.
    pub links: u32,
    /// How many Pages those links are in; each got one new Version.
    pub pages: u32,
    /// How many Pages of earlier imports hold such links but were left as
    /// they are, because the importer may not change them; their links still
    /// lead to Confluence.
    pub skipped: u32,
}

/// Turns the links to Confluence that Pages of earlier imports hold to a
/// page of the space `space_key` into Page links, where `imported` holds the
/// Page this import created from it, by its title. Each Page changed gets one
/// Version by `principal`; one they may not change is counted as skipped,
/// and one in the Trash is left out. `progress` is told each Page looked at,
/// and `problems` each Page that could not be changed.
pub(super) fn link_earlier(
    core: &Core,
    principal: &Principal,
    import_id: &str,
    space_key: &str,
    imported: &HashMap<String, String>,
    progress: super::super::Progress,
    problems: &mut Vec<Problem>,
) -> LinkedEarlier {
    // Everything is created by now, so what goes wrong here is told, and the import stands.
    let earlier = match earlier_pages(core, import_id) {
        Ok(earlier) => earlier,
        Err(error) => {
            eprintln!("finding the Pages of earlier imports from Confluence failed: {error:?}");
            problems.push(Problem::new(
                LINKING,
                "Turtle could not look through the Pages of earlier imports from Confluence, so their links to this space still lead to Confluence. Import the space again to try once more.",
            ));
            return LinkedEarlier::default();
        }
    };
    // The progress counts only the Pages the importer may read, so it tells
    // nothing about the others; those are still looked through, and counted
    // as skipped where they hold links.
    let readable: Vec<bool> = earlier.iter().map(|page_id| may_read(core, principal, page_id)).collect();
    let total = readable.iter().filter(|readable| **readable).count() as u32;
    let mut done = 0;
    progress(Step::Linking { done, total });
    let target = |address: &str| named_by(address).filter(|(key, _)| key == space_key).and_then(|(_, title)| imported.get(&title).cloned());
    let mut linked = LinkedEarlier::default();
    for (page_id, readable) in earlier.iter().zip(readable) {
        match link_page(core, principal, page_id, &target) {
            Ok(Linked::Changed { links }) => {
                linked.links += links;
                linked.pages += 1;
            }
            Ok(Linked::Skipped) => linked.skipped += 1,
            Ok(Linked::Untouched) => {}
            // What went wrong with one Page is told, and the import stands.
            Err(error) => {
                eprintln!("pointing links at imported Pages in Page {page_id} failed: {error:?}");
                // Named only to an importer who may read it.
                let named = crate::ops::tree::get_page(core, principal, crate::ops::tree::PageId { id: page_id.clone() }).ok();
                let page = named.map_or_else(|| "One Page".to_string(), |page| format!("The Page \u{201c}{}\u{201d}", page.output.title));
                problems.push(Problem::new(
                    LINKING,
                    format!("{page} of an earlier import could not be changed, so its links to this space still lead to Confluence. Change them to Page links by hand."),
                ));
            }
        }
        if readable {
            done += 1;
            progress(Step::Linking { done, total });
        }
    }
    linked
}

/// Whether the importer may read a Page, outside the Trash.
fn may_read(core: &Core, principal: &Principal, page_id: &str) -> bool {
    let db = core.db();
    matches!(permissions::in_trash(&db, page_id), Ok(false)) && matches!(permissions::role_on(&db, principal, page_id), Ok(Some(_)))
}

/// What the Problems of linking earlier imports are told under.
const LINKING: &str = "Links from earlier imports";

/// What became of one Page of an earlier import.
enum Linked {
    /// It held no link to point, or is in the Trash.
    Untouched,
    /// This many of its links were pointed, in one new Version.
    Changed { links: u32 },
    /// It holds links to point, but the importer may not change it.
    Skipped,
}

fn link_page(core: &Core, principal: &Principal, page_id: &str, target: &dyn Fn(&str) -> Option<String>) -> Result<Linked, OpError> {
    // Read without opening, so looking through many Pages leaves none in memory.
    if repoint(core.live().content(page_id)?, target).1 == 0 {
        return Ok(Linked::Untouched);
    }
    {
        let db = core.db();
        if permissions::in_trash(&db, page_id)? {
            return Ok(Linked::Untouched);
        }
        if !permissions::role_on(&db, principal, page_id)?.is_some_and(|role| role >= permissions::Role::Write) {
            return Ok(Linked::Skipped);
        }
    }
    // Pointed again under the Page's lock, at what it holds by then.
    let mut links = 0;
    crate::ops::content::change_page(core, principal, page_id, None, |blocks| {
        let (blocks, count) = repoint(blocks, target);
        links = count;
        Ok(blocks)
    })?;
    if let Err(error) = core.let_go_of_page(page_id) {
        eprintln!("letting go of Page {page_id} after pointing its links failed: {error:#}");
    }
    Ok(if links > 0 { Linked::Changed { links } } else { Linked::Untouched })
}

/// The Pages that imports from Confluence other than this one created, in
/// the order they were imported.
fn earlier_pages(core: &Core, import_id: &str) -> Result<Vec<String>, OpError> {
    let db = core.db();
    let mut statement = db.prepare(
        "SELECT node_id FROM confluence_origins WHERE import_id IS NOT ?1 ORDER BY imported_at, rowid",
    )?;
    let pages = statement.query_map([import_id], |row| row.get(0))?.collect::<Result<Vec<String>, _>>()?;
    Ok(pages)
}

/// The content with each link `target` knows turned into a Page link to the
/// Page it names, and how many links were.
fn repoint(mut blocks: Vec<Block>, target: &dyn Fn(&str) -> Option<String>) -> (Vec<Block>, u32) {
    let mut count = 0;
    crate::ops::export::for_each_inline(&mut blocks, &mut |inline| {
        let Inline::Text { marks, .. } = inline else { return };
        let Some(page_id) = marks.link.as_deref().and_then(target) else { return };
        *inline = Inline::PageLink { page_id };
        count += 1;
    });
    (blocks, count)
}

/// The space key and title a link to a page in Confluence names, decoded,
/// if it has the form an import keeps such links in:
/// `…/pages/viewpage.action?spaceKey=<KEY>&title=<Title>`. What comes
/// before `/pages/` is not compared, so the link is found whatever address
/// Confluence was given as.
fn named_by(address: &str) -> Option<(String, String)> {
    let (_, query) = address.rsplit_once("/pages/viewpage.action?")?;
    let (key, title) = query.strip_prefix("spaceKey=")?.split_once("&title=")?;
    Some((decoded(key)?, decoded(title)?))
}

/// The text a query value stands for: `+` as a space and each `%` with two
/// hexadecimal digits as that byte, in UTF-8. Nothing for anything else
/// that cannot be in such a value.
fn decoded(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value.bytes();
    while let Some(byte) = rest.next() {
        match byte {
            b'+' => bytes.push(b' '),
            b'%' => {
                let digits = [rest.next()?, rest.next()?];
                bytes.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
            }
            b'&' | b'=' | b'#' => return None,
            other => bytes.push(other),
        }
    }
    String::from_utf8(bytes).ok()
}
