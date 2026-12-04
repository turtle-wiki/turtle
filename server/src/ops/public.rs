//! What a Public Turtle gives search engines (ADR-0015): its Pages and Areas
//! as anyone reads them without an account, and the list of them for a
//! sitemap. Not operations: the web app's own address of a Page or Area
//! carries them, as HTML. Everything is read as `Principal::PublicReader`,
//! so a search engine gets exactly what a person without an account does.
//!
//! Besides, a Page's Markdown file: its Markdown as it is handed outside
//! Turtle, such as to an LLM, at the Page's own address with `.md`
//! appended, to anyone who may read the Page; and, in a Public Turtle,
//! `llms.txt` and `llms-full.txt`, which list and hold every Page's file.

use super::accounts::Nothing;
use super::areas::{self, Area};
use super::tree::{self, Entry, Kind, PageId, TreeOfArea};
use super::{Core, OpError, Principal};
use crate::model::{Block, Inline, Marks};
use std::collections::HashMap;
use std::fmt::Write as _;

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
    let markdown = super::links::public_markdown_for(core, &blocks)?;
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

/// Where the addresses in a Page's Markdown file lead: to the Pages and
/// Attachments of this Turtle, or to those a Share Link shows, at the
/// link's own addresses. `base` is where this Turtle is reached, without a
/// trailing slash.
pub enum Addresses<'a> {
    Turtle { base: &'a str },
    ShareLink { base: &'a str, secret: &'a str },
}

impl Addresses<'_> {
    /// The full address of a Page.
    pub fn page(&self, page_id: &str, title: &str) -> String {
        match self {
            Addresses::Turtle { base } => format!("{base}{}", readable_address('p', page_id, title)),
            Addresses::ShareLink { base, secret } => format!("{base}/s/{}/p/{}", encoded(secret), encoded(page_id)),
        }
    }

    /// The full address of a Page's Markdown file.
    pub fn markdown(&self, page_id: &str, title: &str) -> String {
        format!("{}.md", self.page(page_id, title))
    }

    /// An address in a Page's content, such as an Attachment's
    /// `/api/attachments/<id>`, as a full address; one that leads outside
    /// Turtle as it is.
    fn file(&self, address: &str) -> String {
        match self {
            Addresses::Turtle { base } => absolute(address, base),
            Addresses::ShareLink { base, secret } => match address.strip_prefix("/api/attachments/") {
                Some(id) => format!("{base}/s/{}/attachments/{id}", encoded(secret)),
                None => absolute(address, base),
            },
        }
    }
}

/// A Page's Markdown file, for the principal, with addresses made by `at`: `# <title>`,
/// its description as a quote when it has one, `Source: <its address>`,
/// then its content. Unlike `get_page_markdown`, which keeps `turtle:`
/// addresses for an Agent to write back, everything in it can be followed
/// from outside Turtle: a Page link is the linked Page's `.md` address, or
/// its text alone when the principal may not read that Page; a Mention is
/// the person's name alone, without `@`; an Attachment or image is its full address.
/// Not found for a Page the principal may not read, as for the Page itself.
pub fn page_file(core: &Core, principal: &Principal, page_id: &str, at: &Addresses) -> Result<String, OpError> {
    let page = tree::get_page(core, principal, PageId { id: page_id.to_string() })?.output;
    let blocks = core.live().content(&page.id)?;
    let titles = super::links::linked_titles(core, principal, &blocks)?;
    let names = super::links::mentioned_names(core, &blocks)?;
    let mut file = format!("# {}\n\n", one_line(&page.title));
    let description = description(&blocks);
    if !description.is_empty() {
        let _ = write!(file, "> {description}\n\n");
    }
    let _ = write!(file, "Source: {}\n\n", at.page(&page.id, &page.title));
    let outside = map_inlines(blocks, &mut |inline| outside_inline(inline, &titles, &names, at));
    file.push_str(&crate::markdown::to_markdown(&outside));
    Ok(file)
}

/// `llms.txt`, as the llms.txt proposal has it, when this is a Public
/// Turtle that is not a Demo; otherwise not found. Under the heading `name`,
/// every Area anyone may read, in order, lists the Pages anyone may read in
/// the order of its tree, each as a link to its Markdown file with its
/// description. A Folder is a line of its own, the Pages in it beneath it.
pub fn llms_index(core: &Core, name: &str, base: &str) -> Result<String, OpError> {
    let reader = public_reader(core, "This Turtle is not public.")?;
    let mut index = format!("# {name}\n");
    for area in areas::list_areas(core, &reader, Nothing {})?.output.areas {
        let _ = write!(index, "\n## {}\n", one_line(&area.name));
        let tree = tree::get_tree(core, &reader, TreeOfArea { area_id: area.id })?.output;
        let mut listed = String::new();
        list_entries(core, &tree.entries, 0, base, &mut listed)?;
        if !listed.is_empty() {
            let _ = write!(index, "\n{listed}");
        }
    }
    Ok(index)
}

/// `llms-full.txt`: the Markdown file of every Page `llms.txt` lists, in
/// its order, separated by a line `---`; not found where it is.
pub fn llms_full(core: &Core, base: &str) -> Result<String, OpError> {
    let reader = public_reader(core, "This Turtle is not public.")?;
    let mut files = Vec::new();
    for area in areas::list_areas(core, &reader, Nothing {})?.output.areas {
        let tree = tree::get_tree(core, &reader, TreeOfArea { area_id: area.id })?.output;
        let mut pages = Vec::new();
        collect_pages(&tree.entries, &mut pages);
        for (id, _) in pages {
            files.push(page_file(core, &reader, &id, &Addresses::Turtle { base })?);
        }
    }
    Ok(files.join("\n---\n\n"))
}

/// The lines of `llms.txt` for some Entries of a tree and what is beneath
/// them, `depth` levels in. A Folder without a Page in it is left out.
fn list_entries(core: &Core, entries: &[Entry], depth: usize, base: &str, into: &mut String) -> Result<(), OpError> {
    for entry in entries {
        let indent = "  ".repeat(depth);
        let title = one_line(&entry.title);
        match entry.kind {
            Kind::Page => {
                let address = readable_address('p', &entry.id, &entry.title);
                let _ = write!(into, "{indent}- [{}]({base}{address}.md)", markdown_text(&title));
                let description = description(&core.live().content(&entry.id)?);
                if !description.is_empty() {
                    let _ = write!(into, ": {description}");
                }
                into.push('\n');
            }
            Kind::Folder => {
                let mut pages = Vec::new();
                collect_pages(&entry.children, &mut pages);
                if pages.is_empty() {
                    continue;
                }
                let _ = writeln!(into, "{indent}- {}", markdown_text(&title));
            }
        }
        list_entries(core, &entry.children, depth + 1, base, into)?;
    }
    Ok(())
}

/// A title or name on one line, as a heading or list item needs it.
fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

/// Text as a Markdown link or list item holds it: the brackets that would
/// end a link's text escaped.
fn markdown_text(text: &str) -> String {
    text.replace('\\', "\\\\").replace('[', "\\[").replace(']', "\\]")
}

/// An element of running text as it is followed from outside Turtle.
fn outside_inline(inline: Inline, titles: &HashMap<String, String>, names: &HashMap<String, String>, at: &Addresses) -> Option<Inline> {
    match inline {
        Inline::PageLink { page_id } => {
            let title = titles.get(&page_id)?;
            let link = at.markdown(&page_id, title);
            Some(Inline::Text { text: title.clone(), marks: Marks { link: Some(link), ..Marks::default() } })
        }
        Inline::Mention { person_id } => {
            names.get(&person_id).map(|name| Inline::Text { text: name.clone(), marks: Marks::default() })
        }
        Inline::Image { src, alt } => Some(Inline::Image { src: at.file(&src), alt }),
        Inline::Text { text, mut marks } => {
            marks.link = marks.link.map(|link| at.file(&link));
            Some(Inline::Text { text, marks })
        }
        other => Some(other),
    }
}

/// An address under this Turtle, such as an Attachment's
/// `/api/attachments/<id>`, under `base`; any other as it is.
fn absolute(address: &str, base: &str) -> String {
    if address.starts_with('/') && !address.starts_with("//") {
        format!("{base}{address}")
    } else {
        address.to_string()
    }
}

/// The content with every element of running text replaced by what `map`
/// makes of it, or left out where it makes nothing.
fn map_inlines(blocks: Vec<Block>, map: &mut dyn FnMut(Inline) -> Option<Inline>) -> Vec<Block> {
    fn inlines(content: Vec<Inline>, map: &mut dyn FnMut(Inline) -> Option<Inline>) -> Vec<Inline> {
        content.into_iter().filter_map(&mut *map).collect()
    }
    blocks
        .into_iter()
        .map(|block| match block {
            Block::Paragraph(content) => Block::Paragraph(inlines(content, map)),
            Block::Heading { level, content } => Block::Heading { level, content: inlines(content, map) },
            Block::Blockquote(children) => Block::Blockquote(map_inlines(children, map)),
            Block::Callout { kind, content } => Block::Callout { kind, content: map_inlines(content, map) },
            Block::BulletList(items) => Block::BulletList(items.into_iter().map(|item| map_inlines(item, map)).collect()),
            Block::OrderedList { start, items } => {
                Block::OrderedList { start, items: items.into_iter().map(|item| map_inlines(item, map)).collect() }
            }
            Block::TaskList(items) => Block::TaskList(
                items
                    .into_iter()
                    .map(|item| crate::model::TaskItem { checked: item.checked, content: map_inlines(item.content, map) })
                    .collect(),
            ),
            Block::Table(rows) => Block::Table(
                rows.into_iter().map(|row| row.into_iter().map(|cell| inlines(cell, map)).collect()).collect(),
            ),
            other @ (Block::CodeBlock { .. } | Block::HorizontalRule | Block::UnknownDirective { .. }) => other,
        })
        .collect()
}

/// The address of a Page (`p`) or Area (`a`) as the web app writes it: its
/// ID, then its title or name in lowercase, each run of anything but letters
/// and digits made a dash.
pub fn readable_address(prefix: char, id: &str, label: &str) -> String {
    let mut readable = String::new();
    for character in label.to_lowercase().chars() {
        if character.is_alphanumeric() {
            readable.push(character);
        } else if !readable.ends_with('-') {
            readable.push('-');
        }
    }
    let readable = readable.trim_matches('-');
    if readable.is_empty() {
        format!("/{prefix}/{}", encoded(id))
    } else {
        format!("/{prefix}/{}/{}", encoded(id), encoded(readable))
    }
}

/// Text as a URL path segment holds it, as `encodeURIComponent` writes it.
pub fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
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
        create_page(core, by, NewPage::with_markdown(entry, Some(markdown.into()))).unwrap().output.id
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
    fn a_pages_markdown_file_holds_only_addresses_that_can_be_followed_from_outside() {
        use crate::ops::permissions::Role;
        use crate::ops::testing::give_role;
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let handbook = create_area(&core, &grace, NewArea { name: "Handbook".into() }).unwrap().output;
        let board = create_area(&core, &grace, NewArea { name: "Board".into() }).unwrap().output;
        give_role(&core, &handbook.id, &ken, Role::Read);
        let setup = new_page(&core, &grace, &handbook.id, None, "Set up", "Steps.");
        let secret = new_page(&core, &grace, &board.id, None, "Layoffs", "Secret.");
        let release = new_page(
            &core,
            &grace,
            &handbook.id,
            None,
            "Release",
            &format!(
                "Ship it.\n\n## Before [](turtle:{setup})\n\n- Read [](turtle:{secret}) and ask [](turtle:member/member-grace).\n- Open [the notes](/api/attachments/a1) or [the site](https://example.org).\n\n![Pipeline](/api/attachments/a2)\n"
            ),
        );

        let file = page_file(&core, &ken, &release, &Addresses::Turtle { base: "https://wiki.example.org" }).unwrap();

        assert_eq!(
            file,
            format!(
                "# Release\n\n> Ship it.\n\nSource: https://wiki.example.org/p/{release}/release\n\nShip it.\n\n## Before [Set up](<https://wiki.example.org/p/{setup}/set-up.md>)\n\n- Read  and ask Grace.\n- Open [the notes](<https://wiki.example.org/api/attachments/a1>) or [the site](<https://example.org>).\n\n![Pipeline](<https://wiki.example.org/api/attachments/a2>)\n"
            )
        );
        let heading_only = new_page(&core, &grace, &handbook.id, None, "Later", "## To do");
        assert_eq!(
            page_file(&core, &ken, &heading_only, &Addresses::Turtle { base: "https://wiki.example.org" }).unwrap(),
            format!("# Later\n\nSource: https://wiki.example.org/p/{heading_only}/later\n\n## To do\n")
        );
        let outsider = member(&core, "Eve", false);
        assert_eq!(page_file(&core, &outsider, &release, &Addresses::Turtle { base: "https://wiki.example.org" }).unwrap_err().kind(), "not_found");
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
