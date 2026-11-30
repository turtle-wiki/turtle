//! What a Public Turtle gives search engines (ADR-0015): its Pages and Areas
//! as anyone reads them without an account, and the list of them for a
//! sitemap. Not operations: the web app's own address of a Page or Area
//! carries them, as HTML. Everything is read as `Principal::PublicReader`,
//! so a search engine gets exactly what a person without an account does.

use super::accounts::Nothing;
use super::areas::{self, Area};
use super::tree::{self, Entry, Kind, PageId, TreeOfArea};
use super::{Core, OpError, Principal};
use crate::model::{Block, Inline};

/// A Page as a search engine is given it.
#[derive(Debug, PartialEq, Eq)]
pub struct PublicPage {
    pub id: String,
    pub title: String,
    pub area: Area,
    /// Its first paragraph, as plain text and at most `DESCRIPTION_LENGTH`
    /// characters; empty when it has none.
    pub description: String,
    /// Its content as Markdown, Page links with the titles anyone may read
    /// and Mentions with the person's name.
    pub markdown: String,
    /// What is beneath it in the tree.
    pub beneath: Vec<Entry>,
}

/// An Area as a search engine is given it.
#[derive(Debug, PartialEq, Eq)]
pub struct PublicArea {
    pub area: Area,
    /// The top of its tree, in order, with what is beneath.
    pub entries: Vec<Entry>,
}

/// A Page or Area in the sitemap.
#[derive(Debug, PartialEq, Eq)]
pub struct Listed {
    /// An Area, or else a Page.
    pub area: bool,
    pub id: String,
    /// The Page's title or the Area's name, for its readable address.
    pub title: String,
    /// When it last changed, in seconds since the Unix epoch: a Page when its
    /// newest Version was recorded, or it was created; an Area when the
    /// newest of its Pages changed, or it was created.
    pub changed_at: i64,
}

/// The longest description, about what search engines show of one.
const DESCRIPTION_LENGTH: usize = 160;

/// The Page as anyone may read it, when this is a Public Turtle; otherwise,
/// and for a Page anyone may not read, not found.
pub fn page(core: &Core, page_id: &str) -> Result<PublicPage, OpError> {
    let reader = public_reader(core, "There is no such Page.")?;
    let page = tree::get_page(core, &reader, PageId { id: page_id.to_string() })?.output;
    let blocks = core.live().content(&page.id)?;
    let markdown = super::links::markdown_for(core, &reader, &blocks)?;
    let tree = tree::get_tree(core, &reader, TreeOfArea { area_id: page.area.id.clone() })?.output;
    let beneath = find(&tree.entries, &page.id).map(|entry| entry.children.clone()).unwrap_or_default();
    Ok(PublicPage { id: page.id, title: page.title, area: page.area, description: description(&blocks), markdown, beneath })
}

/// The Area as anyone may read it, when this is a Public Turtle; otherwise,
/// and for a Personal Area, not found.
pub fn area(core: &Core, area_id: &str) -> Result<PublicArea, OpError> {
    let reader = public_reader(core, "There is no such Area.")?;
    let tree = tree::get_tree(core, &reader, TreeOfArea { area_id: area_id.to_string() })?.output;
    Ok(PublicArea { area: tree.area, entries: tree.entries })
}

/// Every Area and Page anyone may read, each Area followed by its Pages in
/// the order of the tree, when this is a Public Turtle; otherwise not found.
pub fn sitemap(core: &Core) -> Result<Vec<Listed>, OpError> {
    let reader = public_reader(core, "This Turtle is not public.")?;
    let mut listed = Vec::new();
    for area in areas::list_areas(core, &reader, Nothing {})?.output.areas {
        let tree = tree::get_tree(core, &reader, TreeOfArea { area_id: area.id.clone() })?.output;
        let mut pages = Vec::new();
        collect_pages(&tree.entries, &mut pages);
        let db = core.db();
        let area_created: i64 = db.query_row("SELECT created_at FROM areas WHERE id = ?1", [&area.id], |row| row.get(0))?;
        let mut page_entries = Vec::new();
        for (id, title) in pages {
            let changed_at: i64 = db.query_row(
                "SELECT COALESCE((SELECT MAX(recorded_at) FROM versions WHERE page_id = ?1), created_at)
                 FROM nodes WHERE id = ?1",
                [&id],
                |row| row.get(0),
            )?;
            page_entries.push(Listed { area: false, id, title, changed_at });
        }
        let changed_at = page_entries.iter().map(|page| page.changed_at).max().unwrap_or(area_created).max(area_created);
        listed.push(Listed { area: true, id: area.id, title: area.name, changed_at });
        listed.extend(page_entries);
    }
    Ok(listed)
}

/// Whether search engines are given anything: in a Public Turtle that is
/// not a Demo, whose content anyone changes and which is reset.
pub fn indexed(core: &Core) -> bool {
    core.is_public() && core.demo().is_none()
}

/// The reader everything here is read as; refused with `not_found` unless
/// search engines are given this Turtle.
fn public_reader(core: &Core, not_found: &str) -> Result<Principal, OpError> {
    if indexed(core) {
        Ok(Principal::PublicReader)
    } else {
        Err(OpError::NotFound(not_found.into()))
    }
}

fn find<'a>(entries: &'a [Entry], id: &str) -> Option<&'a Entry> {
    entries.iter().find_map(|entry| if entry.id == id { Some(entry) } else { find(&entry.children, id) })
}

fn collect_pages(entries: &[Entry], into: &mut Vec<(String, String)>) {
    for entry in entries {
        if entry.kind == Kind::Page {
            into.push((entry.id.clone(), entry.title.clone()));
        }
        collect_pages(&entry.children, into);
    }
}

/// The words of the first paragraph, on one line, cut at a word to at most
/// `DESCRIPTION_LENGTH` characters; for a Page without one, its first words,
/// headings aside. Page links and Mentions are left out, as search leaves
/// them out, and a paragraph of images alone does not count.
fn description(blocks: &[Block]) -> String {
    let paragraph = blocks.iter().find(|block| {
        matches!(block, Block::Paragraph(content) if !content.iter().all(|inline| matches!(inline, Inline::Image { .. })))
    });
    let text = match paragraph {
        Some(paragraph) => crate::model::plain_text(std::slice::from_ref(paragraph)),
        None => {
            let without_headings: Vec<Block> = blocks.iter().filter(|block| !matches!(block, Block::Heading { .. })).cloned().collect();
            crate::model::plain_text(&without_headings)
        }
    };
    let mut shown = String::new();
    for word in text.split_whitespace() {
        let wanted = shown.chars().count() + usize::from(!shown.is_empty()) + word.chars().count();
        if wanted > DESCRIPTION_LENGTH - 1 {
            shown.push('…');
            return shown;
        }
        if !shown.is_empty() {
            shown.push(' ');
        }
        shown.push_str(word);
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::content::{replace_page, NewContent};
    use crate::ops::testing::{fresh, member, personal_area};
    use crate::ops::tree::{create_folder, create_page, NewEntry, NewPage};

    fn new_page(core: &Core, by: &Principal, area_id: &str, parent_id: Option<&str>, title: &str, markdown: &str) -> String {
        let entry = NewEntry { area_id: area_id.into(), parent_id: parent_id.map(Into::into), title: title.into() };
        create_page(core, by, NewPage { entry, markdown: Some(markdown.into()) }).unwrap().output.id
    }

    #[test]
    fn a_page_of_a_public_turtle_is_given_with_its_first_paragraph_content_and_what_is_beneath() {
        let mut core = fresh();
        core.core.set_public(true);
        let grace = member(&core, "Grace", false);
        let handbook = create_area(&core, &grace, NewArea { name: "Handbook".into() }).unwrap().output;
        let private_note = new_page(&core, &grace, &personal_area(&core, &grace), None, "Diary", "Secret.");
        let install = new_page(
            &core,
            &grace,
            &handbook.id,
            None,
            "Install",
            &format!("# Steps\n\nRun the binary.\nIt starts at once.\n\nSee [](turtle:{private_note}) and ask [](turtle:member/member-grace).\n"),
        );
        let docker = new_page(&core, &grace, &handbook.id, Some(&install), "Docker", "Use compose.");
        let folder = create_folder(&core, &grace, NewEntry { area_id: handbook.id.clone(), parent_id: Some(install.clone()), title: "More".into() }).unwrap().output.id;

        let given = page(&core, &install).unwrap();

        assert_eq!(given.title, "Install");
        assert_eq!(given.area.name, "Handbook");
        assert_eq!(given.description, "Run the binary. It starts at once.");
        assert_eq!(
            given.markdown,
            format!("# Steps\n\nRun the binary. It starts at once.\n\nSee [](turtle:{private_note}) and ask [@Grace](turtle:member/member-grace).\n")
        );
        let beneath: Vec<_> = given.beneath.iter().map(|entry| (entry.id.clone(), entry.kind)).collect();
        assert_eq!(beneath, [(docker, Kind::Page), (folder, Kind::Folder)]);
    }

    #[test]
    fn nothing_is_given_of_a_turtle_that_is_not_public_or_of_a_personal_area() {
        let mut core = fresh();
        let grace = member(&core, "Grace", false);
        let handbook = create_area(&core, &grace, NewArea { name: "Handbook".into() }).unwrap().output;
        let install = new_page(&core, &grace, &handbook.id, None, "Install", "Run it.");
        assert_eq!(page(&core, &install).unwrap_err().kind(), "not_found");
        assert_eq!(area(&core, &handbook.id).unwrap_err().kind(), "not_found");
        assert_eq!(sitemap(&core).unwrap_err().kind(), "not_found");

        core.core.set_public(true);
        let personal = personal_area(&core, &grace);
        let diary = new_page(&core, &grace, &personal, None, "Diary", "Secret.");
        assert_eq!(page(&core, &diary).unwrap_err().kind(), "not_found");
        assert_eq!(area(&core, &personal).unwrap_err().kind(), "not_found");
    }

    #[test]
    fn the_sitemap_lists_every_area_and_page_anyone_reads_with_when_it_changed() {
        let mut core = fresh();
        core.core.set_public(true);
        let grace = member(&core, "Grace", false);
        new_page(&core, &grace, &personal_area(&core, &grace), None, "Diary", "Secret.");
        let empty = create_area(&core, &grace, NewArea { name: "Archive".into() }).unwrap().output;
        let handbook = create_area(&core, &grace, NewArea { name: "Handbook".into() }).unwrap().output;
        let folder = create_folder(&core, &grace, NewEntry { area_id: handbook.id.clone(), parent_id: None, title: "Guides".into() }).unwrap().output.id;
        core.advance(100);
        let install = new_page(&core, &grace, &handbook.id, Some(&folder), "Install", "Run it.");
        core.advance(100);
        replace_page(&core, &grace, NewContent { page_id: install.clone(), markdown: "Run it now.".into() }).unwrap();
        let start = 1_700_000_000;

        let listed: Vec<_> = sitemap(&core).unwrap().into_iter().map(|listed| (listed.area, listed.id, listed.title, listed.changed_at)).collect();

        assert_eq!(
            listed,
            [
                (true, empty.id, "Archive".to_string(), start),
                (true, handbook.id, "Handbook".to_string(), start + 200),
                (false, install, "Install".to_string(), start + 200),
            ]
        );
    }

    #[test]
    fn a_description_is_the_first_paragraph_cut_at_a_word() {
        let long = "word ".repeat(60);
        let blocks = crate::markdown::from_markdown(&format!("# Title\n\n{long}\n\nSecond."));
        let cut = description(&blocks);
        assert!(cut.ends_with("word…"), "{cut}");
        assert!(cut.chars().count() <= DESCRIPTION_LENGTH, "{cut}");
        assert_eq!(description(&crate::markdown::from_markdown("# Only a heading")), "");
        let listed = crate::markdown::from_markdown("# Steps\n\n![Pipeline](/api/attachments/a1)\n\n1. Check the terms.\n2. Release.");
        assert_eq!(description(&listed), "Pipeline Check the terms. Release.");
    }
}
