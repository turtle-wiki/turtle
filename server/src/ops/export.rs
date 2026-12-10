//! Export: an Area or a Subtree as a ZIP of Markdown files that is readable
//! without Turtle. Directories mirror the tree, each Page is a file named
//! after its title, and frontmatter keeps what a later import needs.

use super::tree::{self, Entry, Kind};
use super::{areas, attachments, comment_file, links, tags};
use crate::model::{Block, Inline, Marks};
use super::{Catalogue, Core, OpError, OpResult, Principal};
use anyhow::Context;
use base64::Engine;
use rusqlite::Connection;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Write;

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue
        .add(
            "export",
            "Exports an Area, or the Subtree of one of its Pages or Folders, as a ZIP of Markdown files, returned in base64, or with `as_download` written to a file to fetch from `download_url`. Directories mirror the tree: every Page and Folder is a Markdown file named after its title, and a directory of the same name holds what is beneath it, a Page's Attachments in `_attachments`. Each file starts with frontmatter holding the ID, whether it is a page or a folder, the title, the position among its siblings, a Page's Tags, and for a Template a line `template: area` or `template: workspace`, saying what it is a Template for. Links to Pages in the export are relative paths; links to other Pages keep their `turtle:` address. Pages the caller cannot read are left out. Comments are not content and are left out unless asked for; then each Page that has Comments holds them in `_comments.json` in its directory, which an import brings back. An Export of a whole Area whose mark an Admin chose holds it in `_area.json` at its top: `format` 1, and the `icon` and `color` chosen. Needs the Read Role.",
            export,
        )
        .changes = false;
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ToExport {
    pub area_id: String,
    /// The Page or Folder whose Subtree to export; the whole Area if absent.
    #[serde(default)]
    pub entry_id: Option<String>,
    /// Whether to include the Comments on the Pages: the Threads with their
    /// replies, who wrote them and when. An Export is often handed to
    /// others, and Comments are what a team said among itself, so they are
    /// left out when this is.
    #[serde(default)]
    pub comments: bool,
    /// Whether to make the ZIP a download instead of returning it in
    /// base64: the answer then gives `download_url` in place of `content`.
    /// A large ZIP in base64 takes Turtle several times its size in memory.
    #[serde(default)]
    pub as_download: bool,
}

/// A ZIP of Markdown files.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Export {
    /// A name to save it under, after the Area or the top of the Subtree,
    /// such as "Engineering.zip".
    pub file_name: String,
    /// The ZIP, in base64; absent with `as_download`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// With `as_download`: where to fetch the ZIP, with a GET request as
    /// the same caller. It is sent once, and kept for an hour at most; each
    /// caller has one download at a time, so a newer Export takes its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
}

pub fn export(core: &Core, principal: &Principal, input: ToExport) -> OpResult<Export> {
    areas::signed_in(principal)?;
    // What goes where is decided under one lock, so the tree is seen as it
    // was at one moment; the content is read afterwards, as each Page is now.
    let (name, placed, area_file) = {
        let db = core.db();
        let (name, readable) = readable_subtree(&db, principal, &input.area_id, input.entry_id.as_deref())?;
        // The Area's mark goes with the whole Area, in a file at the top a Page there makes way for.
        let area_file = match input.entry_id {
            None => super::area_marks::exported(&db, &input.area_id)?,
            Some(_) => None,
        };
        let mut names = Names::default();
        if area_file.is_some() {
            names.claim(super::area_marks::FILE_NAME, &[""]);
        }
        let mut placed = Vec::new();
        place(&db, &readable, &[], &mut names, input.comments, &mut placed)?;
        (name, placed, area_file)
    };
    let addresses = Addresses::of(&placed);
    let file_name = format!("{}.zip", file_name_of(&name));
    if input.as_download {
        let mut download = super::downloads::make(core, principal)?;
        write_zip(core, principal, &placed, area_file.as_deref(), &addresses, download.file())?;
        let download_url = download.keep(core, file_name.clone(), "application/zip")?;
        return Ok(Export { file_name, content: None, download_url: Some(download_url) }.into());
    }
    let zip = write_zip(core, principal, &placed, area_file.as_deref(), &addresses, std::io::Cursor::new(Vec::new()))?.into_inner();
    Ok(Export { file_name, content: Some(base64::engine::general_purpose::STANDARD.encode(zip)), download_url: None }.into())
}

/// The Export of a whole Area, as `export` makes it without Comments,
/// written as a ZIP to `to`: what a Backup Target holds of each Area.
pub(super) fn write_area<W: Write + std::io::Seek>(core: &Core, principal: &Principal, area_id: &str, to: W) -> Result<W, OpError> {
    let (placed, area_file) = {
        let db = core.db();
        let (_, readable) = readable_subtree(&db, principal, area_id, None)?;
        // The Area's mark goes with it, as in `export` of a whole Area.
        let area_file = super::area_marks::exported(&db, area_id)?;
        let mut names = Names::default();
        if area_file.is_some() {
            names.claim(super::area_marks::FILE_NAME, &[""]);
        }
        let mut placed = Vec::new();
        place(&db, &readable, &[], &mut names, false, &mut placed)?;
        (placed, area_file)
    };
    write_zip(core, principal, &placed, area_file.as_deref(), &Addresses::of(&placed), to)
}

/// Writes the ZIP of what is placed to `to`, and hands `to` back.
fn write_zip<W: Write + std::io::Seek>(
    core: &Core,
    principal: &Principal,
    placed: &[Placed],
    area_file: Option<&str>,
    addresses: &Addresses,
    to: W,
) -> Result<W, OpError> {
    let mut zip = zip::ZipWriter::new(to);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    if let Some(content) = area_file {
        zip.start_file(super::area_marks::FILE_NAME, options).context("adding a file")?;
        zip.write_all(content.as_bytes()).context("writing a file")?;
    }
    for entry in placed {
        zip.start_file(entry.file(), options).context("adding a file")?;
        zip.write_all(entry_file(core, principal, entry, addresses)?.as_bytes()).context("writing a file")?;
        if entry.has_directory {
            zip.add_directory(entry.directory(), options).context("adding a directory")?;
        }
        if !entry.attachments.is_empty() {
            zip.add_directory(format!("{}{ATTACHMENTS}/", entry.directory()), options).context("adding a directory")?;
        }
        for attachment in &entry.attachments {
            let stored = core.attachments_dir().join(&attachment.content_hash);
            let content = match std::fs::read(&stored) {
                Ok(content) => content,
                // Its Page was removed for good since the tree was read,
                // taking the file along: it is left out, as the Page would
                // have been a moment later.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(anyhow::Error::from(error).context(format!("reading {}", stored.display())).into()),
            };
            zip.start_file(attachment.path.join("/"), options).context("adding a file")?;
            zip.write_all(&content).context("writing a file")?;
        }
        if entry.comments {
            // Seen from the Page's directory, where the file is.
            let mut from = entry.within.clone();
            from.push(entry.name.clone());
            let point = |blocks: &mut [Block]| point_into_export(blocks, &from, addresses);
            // None when its last Thread went since the tree was read.
            if let Some(comments) = comment_file::exported(core, principal, &entry.id, &point)? {
                zip.start_file(format!("{}{}", entry.directory(), comment_file::FILE_NAME), options).context("adding a file")?;
                zip.write_all(comments.as_bytes()).context("writing a file")?;
            }
        }
    }
    Ok(zip.finish().context("finishing the ZIP")?)
}

/// What an Export of the Area, or of the Subtree of `entry_id` in it, holds:
/// its name, after the Area or the top of the Subtree, and the Pages and
/// Folders the principal can read, in tree order.
pub(super) fn readable_subtree(
    db: &Connection,
    principal: &Principal,
    area_id: &str,
    entry_id: Option<&str>,
) -> Result<(String, Vec<Entry>), OpError> {
    let area = areas::readable_area(db, principal, area_id)?;
    // The tree leaves out what the principal cannot read, and lifts what
    // they can read beneath it into its place.
    Ok(match entry_id {
        None => (area.name.clone(), tree::beneath(db, principal, &area.id, &tree::root_of(db, &area.id)?)?),
        Some(id) => {
            let found = tree::readable_entry(db, principal, id, None)?;
            if found.area_id != area.id {
                return Err(OpError::NotFound("There is no such Page or Folder.".into()));
            }
            let children = tree::beneath(db, principal, &area.id, id)?;
            let top = Entry { id: id.to_string(), kind: found.kind, title: found.title.clone(), role: found.role, own_grants: false, template: super::templates::template_of(db, id)?, children };
            (found.title, vec![top])
        }
    })
}

/// A Page or Folder with its place in the export.
struct Placed {
    id: String,
    kind: Kind,
    title: String,
    /// The directory it is in, from the top of the export down.
    within: Vec<String>,
    /// Its name in that directory: a Page's file adds `.md`.
    name: String,
    /// Counted from 1 among its siblings in the export.
    position: usize,
    tags: Vec<String>,
    /// What a Page is a Template for, if it is one.
    template: Option<super::templates::TemplateFor>,
    /// Whether it has a directory, for what is beneath it: a Folder always does.
    has_directory: bool,
    /// A Page's Attachments, which are in its directory.
    attachments: Vec<PlacedAttachment>,
    /// Whether the Page's Comments go into its directory: they were asked for and it has some.
    comments: bool,
}

struct PlacedAttachment {
    id: String,
    content_hash: String,
    /// From the top of the export down, its name last.
    path: Vec<String>,
}

impl Placed {
    fn directory(&self) -> String {
        format!("{}/", path(&self.within, &self.name))
    }

    fn file(&self) -> String {
        self.file_path().join("/")
    }

    /// Its file, from the top of the export down.
    fn file_path(&self) -> Vec<String> {
        let mut path = self.within.clone();
        path.push(format!("{}.md", self.name));
        path
    }
}

fn path(within: &[String], name: &str) -> String {
    within.iter().map(String::as_str).chain([name]).collect::<Vec<_>>().join("/")
}

/// Gives each of these siblings, and everything beneath them, its place in
/// the directory `within`, in which `names` are taken.
fn place(db: &Connection, entries: &[Entry], within: &[String], names: &mut Names, with_comments: bool, out: &mut Vec<Placed>) -> Result<(), OpError> {
    for (index, entry) in entries.iter().enumerate() {
        // Every Entry is a file, and a directory of the same name holds what is beneath it.
        let name = names.claim(&file_name_of(&entry.title), &["", ".md"]);
        let attachments = match entry.kind {
            Kind::Page => attachments::stored_of(db, &entry.id)?,
            Kind::Folder => Vec::new(),
        };
        let comments = with_comments
            && entry.kind == Kind::Page
            && db.query_row("SELECT EXISTS (SELECT 1 FROM comment_threads WHERE page_id = ?1)", [&entry.id], |row| row.get(0))?;
        let mut beneath = within.to_vec();
        beneath.push(name.clone());
        let at = out.len();
        out.push(Placed {
            id: entry.id.clone(),
            kind: entry.kind,
            title: entry.title.clone(),
            within: within.to_vec(),
            name,
            position: index + 1,
            tags: tags::tags_of(db, &entry.id)?,
            template: entry.template,
            has_directory: entry.kind == Kind::Folder || !entry.children.is_empty() || !attachments.is_empty() || comments,
            attachments: Vec::new(),
            comments,
        });
        let mut names_beneath = Names::default();
        // Attachments have a directory of their own, so an import tells
        // them from Pages; a Page beneath named like it makes way.
        if entry.kind == Kind::Page {
            names_beneath.claim(ATTACHMENTS, &[""]);
        }
        // So do its Comments' file, where an Export holds Comments.
        if comments {
            names_beneath.claim(comment_file::FILE_NAME, &[""]);
        }
        place(db, &entry.children, &beneath, &mut names_beneath, with_comments, out)?;
        let mut attachment_names = Names::default();
        out[at].attachments = attachments
            .into_iter()
            .map(|(attachment, content_hash)| {
                let whole = file_name_of(&attachment.name);
                let (stem, extension) = match whole.rsplit_once('.') {
                    Some((stem, extension)) if !stem.is_empty() => (stem.to_string(), format!(".{extension}")),
                    _ => (whole, String::new()),
                };
                let name = attachment_names.claim(&stem, &[&extension]);
                let mut path = beneath.clone();
                path.extend([ATTACHMENTS.to_string(), format!("{name}{extension}")]);
                PlacedAttachment { id: attachment.id, content_hash, path }
            })
            .collect();
    }
    Ok(())
}

/// The directory in a Page's directory that holds its Attachments.
const ATTACHMENTS: &str = "_attachments";

/// Where each Page and Attachment of the export is, from its top down, by
/// ID, and each Page's title.
struct Addresses {
    pages: HashMap<String, (Vec<String>, String)>,
    attachments: HashMap<String, Vec<String>>,
}

impl Addresses {
    fn of(placed: &[Placed]) -> Addresses {
        let pages = placed
            .iter()
            .filter(|entry| entry.kind == Kind::Page)
            .map(|page| (page.id.clone(), (page.file_path(), page.title.clone())))
            .collect();
        let attachments = placed
            .iter()
            .flat_map(|page| &page.attachments)
            .map(|attachment| (attachment.id.clone(), attachment.path.clone()))
            .collect();
        Addresses { pages, attachments }
    }

    /// Where an Attachment address of Turtle's points in the export, if it
    /// is to one of the export's Attachments.
    fn attachment(&self, address: &str) -> Option<&Vec<String>> {
        self.attachments.get(attachment_id(address)?)
    }
}

/// How content refers to an Attachment, followed by its ID.
const ATTACHMENT_ADDRESS: &str = "/api/attachments/";

/// The ID of the Attachment an address of Turtle's points to, if it points to one.
pub(super) fn attachment_id(address: &str) -> Option<&str> {
    address.strip_prefix(ATTACHMENT_ADDRESS).filter(|id| !id.is_empty())
}

/// The path from a file in the directory `from` to `to`, as a link writes
/// it. `#` and `%` would be read as part of an address, so they are encoded.
fn relative(from: &[String], to: &[String]) -> String {
    let (directory, _) = to.split_at(to.len() - 1);
    let shared = from.iter().zip(directory).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n("..", from.len() - shared);
    let down = to[shared..].iter().map(String::as_str);
    let path = up.chain(down).collect::<Vec<_>>().join("/");
    path.replace('%', "%25").replace('#', "%23")
}

/// Points what refers to the export's Pages and Attachments at their files,
/// as seen from a file in the directory `from`.
fn point_into_export(blocks: &mut [Block], from: &[String], addresses: &Addresses) {
    for_each_inline(blocks, &mut |inline| match inline {
        Inline::Image { src, .. } => {
            if let Some(to) = addresses.attachment(src) {
                *src = relative(from, to);
            }
        }
        Inline::Text { marks: Marks { link: Some(href), .. }, .. } => {
            if let Some(to) = addresses.attachment(href) {
                *href = relative(from, to);
            }
        }
        // A file has no Page link, so one becomes a link to the file, with
        // the Page's title as its text.
        Inline::PageLink { page_id } => {
            if let Some((to, title)) = addresses.pages.get(page_id) {
                let marks = Marks { link: Some(relative(from, to)), ..Marks::default() };
                *inline = Inline::Text { text: title.clone(), marks };
            }
        }
        // A Mention stays one, as `[@Name](turtle:member/<ID>)`, for the import to read back.
        Inline::Text { .. }
        | Inline::HardBreak
        | Inline::Mention { .. }
        | Inline::UnknownDirective { .. }
        | Inline::Status { .. } => {}
    });
}

pub(super) fn for_each_inline(blocks: &mut [Block], change: &mut impl FnMut(&mut Inline)) {
    for block in blocks {
        match block {
            Block::Paragraph(content) | Block::Heading { content, .. } => content.iter_mut().for_each(&mut *change),
            Block::Blockquote(children) | Block::Callout { content: children, .. } => for_each_inline(children, change),
            Block::BulletList(items) | Block::OrderedList { items, .. } => {
                items.iter_mut().for_each(|item| for_each_inline(item, change))
            }
            Block::TaskList(items) => items.iter_mut().for_each(|item| for_each_inline(&mut item.content, change)),
            Block::Table(rows) => rows.iter_mut().flatten().flatten().for_each(&mut *change),
            Block::CodeBlock { .. } | Block::HorizontalRule | Block::UnknownDirective { .. } => {}
        }
    }
}

/// The names taken in one directory. File systems that ignore case would
/// take two names differing only in case for one.
#[derive(Default)]
pub(super) struct Names(HashSet<String>);

impl Names {
    /// The first of `stem`, `stem (2)`, `stem (3)`… that is free with every
    /// suffix, all of which it then takes.
    pub(super) fn claim(&mut self, stem: &str, suffixes: &[&str]) -> String {
        let candidates = std::iter::once(stem.to_string()).chain((2..).map(|n| format!("{stem} ({n})")));
        for candidate in candidates {
            let taken: Vec<String> = suffixes.iter().map(|suffix| format!("{candidate}{suffix}").to_lowercase()).collect();
            if taken.iter().all(|name| !self.0.contains(name)) {
                self.0.extend(taken);
                return candidate;
            }
        }
        unreachable!("the candidates never run out")
    }
}

/// A name for a file that any common file system accepts and that shows the
/// title: characters some refuse become `-`, and it is never hidden or empty.
pub(super) fn file_name_of(title: &str) -> String {
    let replaced: String = title
        .chars()
        .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c })
        .collect();
    let trimmed = replaced.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).trim_start();
    // Most file systems allow 255 bytes; this leaves room for ` (2).md`.
    let mut name = String::new();
    for c in trimmed.chars() {
        if name.len() + c.len_utf8() > 200 {
            break;
        }
        name.push(c);
    }
    // Windows refuses these names, whatever follows a dot.
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
        "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let base = name.split('.').next().unwrap_or_default().trim_end();
    if name.is_empty() {
        "Untitled".into()
    } else if RESERVED.iter().any(|reserved| reserved.eq_ignore_ascii_case(base)) {
        format!("{name}-")
    } else {
        name
    }
}

/// An Entry's file: frontmatter, then a Page's content in Markdown.
fn entry_file(core: &Core, principal: &Principal, entry: &Placed, addresses: &Addresses) -> Result<String, OpError> {
    let quoted = |text: &str| serde_json::to_string(text).expect("a string serialises");
    let mut file = format!(
        "---\nid: {}\nkind: {}\ntitle: {}\nposition: {}\n",
        quoted(&entry.id),
        entry.kind.stored(),
        quoted(&entry.title),
        entry.position,
    );
    if entry.kind == Kind::Folder {
        file.push_str("---\n");
        return Ok(file);
    }
    let page = entry;
    let tags: Vec<String> = page.tags.iter().map(|tag| quoted(tag)).collect();
    file.push_str(&format!("tags: [{}]\n", tags.join(", ")));
    // Only a Template has the line, so a Page that is none is exported as
    // it was before there were Templates.
    if let Some(template) = page.template {
        file.push_str(&format!("template: {}\n", template.stored()));
    }
    file.push_str("---\n");
    let mut blocks = core.live().content(&page.id)?;
    point_into_export(&mut blocks, &page.within, addresses);
    // A link to a Page outside the export stays a Page link, shown as
    // get_page_markdown shows it.
    let markdown = links::markdown_for(core, principal, &blocks)?;
    if !markdown.is_empty() {
        file.push('\n');
        file.push_str(&markdown);
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::attachments::{attach_file, NewAttachment};
    use crate::ops::content::{replace_page, NewContent};
    use crate::ops::permissions::{Holder, Role};
    use crate::ops::testing::{fresh, give_role, member};
    use crate::ops::tags::{add_tag, PageTag};
    use crate::ops::tree::{create_folder, create_page, NewEntry, NewPage};
    use base64::Engine;
    use std::collections::BTreeMap;
    use std::io::Read;

    fn area(core: &Core, admin: &Principal, name: &str) -> String {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output.id
    }

    /// Creates a Page with content, beneath `parent` or at the top of the Area.
    fn page(core: &Core, writer: &Principal, area_id: &str, parent: Option<&str>, title: &str, markdown: &str) -> String {
        let entry = NewEntry { area_id: area_id.into(), parent_id: parent.map(Into::into), title: title.into() };
        let markdown = (!markdown.is_empty()).then(|| markdown.to_string());
        create_page(core, writer, NewPage::with_markdown(entry, markdown)).unwrap().output.id
    }

    /// What the ZIP holds: each file's path with its text, and each
    /// directory's path, ending in `/`, with nothing.
    fn unzip(export: &Export) -> BTreeMap<String, String> {
        files_of(base64::engine::general_purpose::STANDARD.decode(export.content.as_ref().unwrap()).unwrap())
    }

    fn files_of(bytes: Vec<u8>) -> BTreeMap<String, String> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut files = BTreeMap::new();
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            files.insert(file.name().unwrap().to_string(), text);
        }
        files
    }

    fn export_area(core: &Core, reader: &Principal, area_id: &str) -> BTreeMap<String, String> {
        unzip(&export(core, reader, ToExport { area_id: area_id.into(), entry_id: None, comments: false, as_download: false }).unwrap().output)
    }

    fn as_download(core: &Core, reader: &Principal, area_id: &str) -> Export {
        export(core, reader, ToExport { area_id: area_id.into(), entry_id: None, comments: false, as_download: true }).unwrap().output
    }

    /// The ID of the download at `url`, as `GET /api/downloads/{id}` takes it.
    fn download_id(url: &str) -> &str {
        url.strip_prefix("/api/downloads/").expect("a download's address")
    }

    fn fetched(core: &Core, by: &Principal, url: &str) -> Result<Vec<u8>, String> {
        let mut taken = super::super::downloads::take(core, by, download_id(url)).map_err(|refused| refused.message().to_string())?;
        let mut bytes = Vec::new();
        taken.file.read_to_end(&mut bytes).unwrap();
        assert_eq!(taken.bytes, bytes.len() as u64);
        assert_eq!((taken.file_name.as_str(), taken.content_type), ("Engineering.zip", "application/zip"));
        Ok(bytes)
    }

    const NO_DOWNLOAD: &str =
        "There is no such download. A download is sent once, gives way to a newer one of yours and is kept for an hour at most. Export again.";

    #[test]
    fn an_export_as_a_download_holds_what_one_in_base64_holds_and_is_fetched_once_by_whoever_made_it() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace, "Engineering");
        give_role(&core, &area_id, &ken, Role::Read);
        page(&core, &grace, &area_id, None, "Runbook", "Restart the *server*.");

        let download = as_download(&core, &grace, &area_id);

        assert_eq!(download.file_name, "Engineering.zip");
        assert_eq!(download.content, None);
        let url = download.download_url.unwrap();
        assert_eq!(fetched(&core, &ken, &url), Err(NO_DOWNLOAD.to_string()), "someone else's download");
        assert_eq!(files_of(fetched(&core, &grace, &url).unwrap()), export_area(&core, &grace, &area_id));
        assert_eq!(fetched(&core, &grace, &url), Err(NO_DOWNLOAD.to_string()), "a download fetched before");
    }

    #[test]
    fn a_download_gives_way_to_a_newer_one_and_is_kept_for_an_hour_at_most() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");

        let first = as_download(&core, &grace, &area_id).download_url.unwrap();
        let second = as_download(&core, &grace, &area_id).download_url.unwrap();
        assert_eq!(fetched(&core, &grace, &first), Err(NO_DOWNLOAD.to_string()));
        assert!(fetched(&core, &grace, &second).is_ok());

        let third = as_download(&core, &grace, &area_id).download_url.unwrap();
        core.advance(60 * 60);
        assert_eq!(fetched(&core, &grace, &third), Err(NO_DOWNLOAD.to_string()));
        assert_eq!(std::fs::read_dir(core.downloads_dir()).unwrap().count(), 0, "files left behind");
    }

    #[test]
    fn an_area_is_exported_as_markdown_files_in_directories_that_mirror_its_tree() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let runbook = page(&core, &grace, &area_id, None, "Runbook", "Restart the *server*.");
        let deploy = page(&core, &grace, &area_id, Some(&runbook), "Deploy", "");

        let files = export_area(&core, &grace, &area_id);

        assert_eq!(files.keys().collect::<Vec<_>>(), ["Runbook.md", "Runbook/", "Runbook/Deploy.md"]);
        assert_eq!(
            files["Runbook.md"],
            format!("---\nid: \"{runbook}\"\nkind: page\ntitle: \"Runbook\"\nposition: 1\ntags: []\n---\n\nRestart the *server*.\n")
        );
        assert_eq!(
            files["Runbook/Deploy.md"],
            format!("---\nid: \"{deploy}\"\nkind: page\ntitle: \"Deploy\"\nposition: 1\ntags: []\n---\n")
        );
    }

    #[test]
    fn what_a_backup_holds_of_an_area_is_its_export_with_its_mark() {
        use crate::ops::area_marks::{set_area_mark, AreaColor, AreaIcon, NewAreaMark};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        page(&core, &grace, &area_id, None, "Runbook", "Restart the *server*.");
        set_area_mark(&core, &grace, NewAreaMark { area_id: area_id.clone(), icon: Some(AreaIcon::Rocket), color: Some(AreaColor::Blue) }).unwrap();

        let written = write_area(&core, &grace, &area_id, std::io::Cursor::new(Vec::new())).unwrap().into_inner();

        let files = files_of(written);
        assert_eq!(files, export_area(&core, &grace, &area_id));
        assert!(files.contains_key("_area.json"));
    }

    #[test]
    fn an_export_of_a_whole_area_holds_its_chosen_mark_at_its_top() {
        use crate::ops::area_marks::{set_area_mark, AreaColor, AreaIcon, NewAreaMark};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let runbook = page(&core, &grace, &area_id, None, "Runbook", "");
        // Nothing chosen: the Export is what it was before Areas had marks.
        assert_eq!(export_area(&core, &grace, &area_id).keys().collect::<Vec<_>>(), ["Runbook.md"]);

        let mark = |icon, color| NewAreaMark { area_id: area_id.clone(), icon, color };
        set_area_mark(&core, &grace, mark(Some(AreaIcon::Rocket), Some(AreaColor::Blue))).unwrap();
        let files = export_area(&core, &grace, &area_id);
        assert_eq!(files.keys().collect::<Vec<_>>(), ["Runbook.md", "_area.json"]);
        assert_eq!(files["_area.json"], "{\n  \"format\": 1,\n  \"icon\": \"rocket\",\n  \"color\": \"blue\"\n}\n");

        // Only what is chosen.
        set_area_mark(&core, &grace, mark(None, Some(AreaColor::Teal))).unwrap();
        assert_eq!(export_area(&core, &grace, &area_id)["_area.json"], "{\n  \"format\": 1,\n  \"color\": \"teal\"\n}\n");

        // An Export of a Subtree is no Export of the Area.
        let subtree = ToExport { area_id: area_id.clone(), entry_id: Some(runbook), comments: false, as_download: false };
        assert_eq!(unzip(&export(&core, &grace, subtree).unwrap().output).keys().collect::<Vec<_>>(), ["Runbook.md"]);
    }

    #[test]
    fn a_page_at_the_top_named_like_the_file_of_the_mark_makes_way() {
        use crate::ops::area_marks::{set_area_mark, AreaColor, NewAreaMark};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let named = page(&core, &grace, &area_id, None, "_area.json", "");
        set_area_mark(&core, &grace, NewAreaMark { area_id: area_id.clone(), icon: None, color: Some(AreaColor::Red) }).unwrap();

        let files = export_area(&core, &grace, &area_id);

        assert_eq!(files.keys().collect::<Vec<_>>(), ["_area.json", "_area.json (2).md"]);
        assert!(files["_area.json (2).md"].starts_with(&format!("---\nid: \"{named}\"\nkind: page\ntitle: \"_area.json\"\n")));
    }

    #[test]
    fn directives_turtle_does_not_know_are_exported_as_they_were_written() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let content = "Plan :acme.demo[hi *there*]{x=1} today.\n\n:::acme.board{x=1}\n- [ ] *odd*   spacing\n:::\n";
        page(&core, &grace, &area_id, None, "Board", content);

        let files = export_area(&core, &grace, &area_id);

        assert!(files["Board.md"].ends_with(&format!("---\n\n{content}")), "{}", files["Board.md"]);
    }

    #[test]
    fn statuses_are_exported_as_directives() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let content = "| Task | State |\n| --- | --- |\n| Build | :status[On track]{color=green} |\n| Ship | :status[Idle] |\n";
        page(&core, &grace, &area_id, None, "Board", content);

        let files = export_area(&core, &grace, &area_id);

        let expected = "| Task | State |\n| --- | --- |\n| Build | :status[On track]{color=green} |\n| Ship | :status[Idle]{color=grey} |\n";
        assert!(files["Board.md"].ends_with(&format!("---\n\n{expected}")), "{}", files["Board.md"]);
    }

    /// The frontmatter line of a file that starts with the given key.
    fn frontmatter<'a>(file: &'a str, key: &str) -> &'a str {
        file.lines().find(|line| line.starts_with(&format!("{key}: "))).unwrap()
    }

    #[test]
    fn file_names_come_from_titles_and_are_unique_among_siblings() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let folder = NewEntry { area_id: area_id.clone(), parent_id: None, title: "Notes".into() };
        let notes = create_folder(&core, &grace, folder).unwrap().output.id;
        page(&core, &grace, &area_id, None, "notes", "");
        page(&core, &grace, &area_id, None, "Notes", "");
        page(&core, &grace, &area_id, None, "CI/CD: \"why?\"", "");
        page(&core, &grace, &area_id, None, ".env", "");
        page(&core, &grace, &area_id, None, "con.txt", "");

        let files = export_area(&core, &grace, &area_id);

        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            ["CI-CD- -why--.md", "Notes (3).md", "Notes.md", "Notes/", "con.txt-.md", "env.md", "notes (2).md"]
        );
        // A Folder's file holds only what an import needs to make it again.
        assert_eq!(files["Notes.md"], format!("---\nid: \"{notes}\"\nkind: folder\ntitle: \"Notes\"\nposition: 1\n---\n"));
        assert_eq!(frontmatter(&files["notes (2).md"], "position"), "position: 2");
        assert_eq!(frontmatter(&files["Notes (3).md"], "title"), "title: \"Notes\"");
        assert_eq!(frontmatter(&files["Notes (3).md"], "position"), "position: 3");
        assert_eq!(frontmatter(&files["CI-CD- -why--.md"], "title"), "title: \"CI/CD: \\\"why?\\\"\"");
    }

    #[test]
    fn a_templates_file_says_what_it_is_a_template_for_and_no_other_file_says_anything() {
        use crate::ops::templates::{set_template, TemplateFor, TemplateMark};
        let core = fresh();
        let grace = member(&core, "Grace", true);
        let area_id = area(&core, &grace, "Engineering");
        let runbook = page(&core, &grace, &area_id, None, "Runbook", "Steps");
        let record = page(&core, &grace, &area_id, None, "Decision record", "");
        let notes = page(&core, &grace, &area_id, None, "Notes", "Hello");
        set_template(&core, &grace, TemplateMark { page_id: runbook.clone(), template: Some(TemplateFor::Area) }).unwrap();
        set_template(&core, &grace, TemplateMark { page_id: record.clone(), template: Some(TemplateFor::Workspace) }).unwrap();

        let files = export_area(&core, &grace, &area_id);

        assert_eq!(
            files["Runbook.md"],
            format!("---\nid: \"{runbook}\"\nkind: page\ntitle: \"Runbook\"\nposition: 1\ntags: []\ntemplate: area\n---\n\nSteps\n")
        );
        assert_eq!(frontmatter(&files["Decision record.md"], "template"), "template: workspace");
        // A Page that is no Template is exported as it was before there were any.
        assert_eq!(files["Notes.md"], format!("---\nid: \"{notes}\"\nkind: page\ntitle: \"Notes\"\nposition: 3\ntags: []\n---\n\nHello\n"));
    }

    #[test]
    fn each_file_carries_its_pages_tags() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let runbook = page(&core, &grace, &area_id, None, "Runbook", "");
        for tag in ["Ops", "Postmortem"] {
            add_tag(&core, &grace, PageTag { page_id: runbook.clone(), tag: tag.into() }).unwrap();
        }

        let files = export_area(&core, &grace, &area_id);

        assert_eq!(frontmatter(&files["Runbook.md"], "tags"), "tags: [\"ops\", \"postmortem\"]");
    }

    fn write(core: &Core, writer: &Principal, page_id: &str, markdown: &str) {
        replace_page(core, writer, NewContent { page_id: page_id.into(), markdown: markdown.into() }).unwrap();
    }

    fn attach(core: &Core, writer: &Principal, page_id: &str, name: &str, content: &str) -> String {
        let content = base64::engine::general_purpose::STANDARD.encode(content);
        let input = NewAttachment { page_id: page_id.into(), name: name.into(), content };
        attach_file(core, writer, input).unwrap().output.id
    }

    #[test]
    fn attachments_sit_apart_in_their_pages_directory_and_are_referenced_by_relative_path() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let runbook = page(&core, &grace, &area_id, None, "Runbook", "");
        page(&core, &grace, &area_id, Some(&runbook), "Deploy", "");
        page(&core, &grace, &area_id, Some(&runbook), "_attachments", "");
        let diagram = attach(&core, &grace, &runbook, "diagram.png", "first diagram");
        let second = attach(&core, &grace, &runbook, "Diagram.png", "second diagram");
        let log = attach(&core, &grace, &runbook, "Deploy.md", "a log");
        let markdown = format!(
            "![Flow](/api/attachments/{diagram}) ![Flow](/api/attachments/{second})\n\nSee [the log](/api/attachments/{log})."
        );
        replace_page(&core, &grace, NewContent { page_id: runbook.clone(), markdown }).unwrap();

        let files = export_area(&core, &grace, &area_id);

        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            [
                "Runbook.md",
                "Runbook/",
                "Runbook/Deploy.md",
                "Runbook/_attachments (2).md",
                "Runbook/_attachments/",
                "Runbook/_attachments/Deploy.md",
                "Runbook/_attachments/Diagram (2).png",
                "Runbook/_attachments/diagram.png",
            ]
        );
        assert_eq!(files["Runbook/_attachments/diagram.png"], "first diagram");
        assert_eq!(files["Runbook/_attachments/Diagram (2).png"], "second diagram");
        assert_eq!(files["Runbook/_attachments/Deploy.md"], "a log");
        assert!(files["Runbook.md"].ends_with(
            "\n![Flow](<Runbook/_attachments/diagram.png>) ![Flow](<Runbook/_attachments/Diagram (2).png>)\n\nSee [the log](<Runbook/_attachments/Deploy.md>).\n"
        ));
    }

    #[test]
    fn links_to_pages_in_the_export_are_relative_paths() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let guides = NewEntry { area_id: area_id.clone(), parent_id: None, title: "Guides #1".into() };
        let guides = create_folder(&core, &grace, guides).unwrap().output.id;
        let setup = page(&core, &grace, &area_id, Some(&guides), "Set up", "");
        let runbook = page(&core, &grace, &area_id, None, "Runbook", &format!("Start with [](turtle:{setup})."));
        write(&core, &grace, &setup, &format!("Then read [](turtle:{runbook})."));

        let files = export_area(&core, &grace, &area_id);

        assert!(files["Runbook.md"].ends_with("\nStart with [Set up](<Guides %231/Set up.md>).\n"));
        assert!(files["Guides #1/Set up.md"].ends_with("\nThen read [Runbook](<../Runbook.md>).\n"));
    }

    #[test]
    fn a_mention_is_exported_with_the_current_name_and_reads_back_as_one() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        member(&core, "Ken", false);
        let area_id = area(&core, &grace, "Engineering");
        page(&core, &grace, &area_id, None, "Runbook", "Ask [@Kenny](turtle:member/member-ken).");

        let files = export_area(&core, &grace, &area_id);

        let written = "Ask [@Ken](turtle:member/member-ken).\n";
        assert!(files["Runbook.md"].ends_with(&format!("\n{written}")));
        assert_eq!(crate::markdown::to_markdown(&crate::markdown::from_markdown(written)), "Ask [@](turtle:member/member-ken).\n");
    }

    #[test]
    fn a_subtree_is_exported_alone_and_links_out_of_it_keep_their_turtle_address() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace, "Engineering");
        let kens_area = area(&core, &ken, "Payroll");
        let salaries = page(&core, &ken, &kens_area, None, "Salaries", "");
        let overview = page(&core, &grace, &area_id, None, "Overview", "");
        let runbook = page(&core, &grace, &area_id, None, "Runbook", "");
        let deploy = page(&core, &grace, &area_id, Some(&runbook), "Deploy", "");
        let markdown = format!("See [](turtle:{overview}), [](turtle:{salaries}) and [](turtle:{deploy}).");
        write(&core, &grace, &runbook, &markdown);

        let exported = export(&core, &grace, ToExport { area_id: area_id.clone(), entry_id: Some(runbook), comments: false, as_download: false }).unwrap().output;
        let files = unzip(&exported);

        assert_eq!(exported.file_name, "Runbook.zip");
        assert_eq!(files.keys().collect::<Vec<_>>(), ["Runbook.md", "Runbook/", "Runbook/Deploy.md"]);
        assert!(files["Runbook.md"].ends_with(&format!(
            "\nSee [Overview](turtle:{overview}), [No access](turtle:{salaries}) and [Deploy](<Runbook/Deploy.md>).\n"
        )));
    }


    #[test]
    fn pages_the_exporter_cannot_read_are_left_out_and_what_they_can_read_beneath_takes_their_place() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace, "Engineering");
        give_role(&core, &area_id, &ken, Role::Read);
        let runbook = page(&core, &grace, &area_id, None, "Runbook", "");
        let secrets = page(&core, &grace, &area_id, Some(&runbook), "Secrets", "");
        let rotation = page(&core, &grace, &area_id, Some(&secrets), "Rotation", "");
        write(&core, &grace, &runbook, &format!("Keep [](turtle:{secrets}) safe."));
        // Secrets has Grants of its own, which leave Ken out; Rotation, beneath it, lets him read again.
        let Principal::Member { id: grace_id, .. } = &grace else { unreachable!() };
        let Principal::Member { id: ken_id, .. } = &ken else { unreachable!() };
        let db = core.db();
        for (node, holder, role) in [(&secrets, grace_id, Role::Admin), (&rotation, ken_id, Role::Read)] {
            crate::ops::permissions::set_own_grants(&db, node, true).unwrap();
            crate::ops::permissions::grant(&db, node, &Holder::Member(holder.clone()), role).unwrap();
        }
        drop(db);

        let files = export_area(&core, &ken, &area_id);

        assert_eq!(files.keys().collect::<Vec<_>>(), ["Runbook.md", "Runbook/", "Runbook/Rotation.md"]);
        assert!(files["Runbook.md"].ends_with(&format!("\nKeep [No access](turtle:{secrets}) safe.\n")));
        let hidden = export(&core, &ken, ToExport { area_id: area_id.clone(), entry_id: Some(secrets), comments: false, as_download: false }).unwrap_err();
        let made_up = export(&core, &ken, ToExport { area_id, entry_id: Some("made-up".into()), comments: false, as_download: false }).unwrap_err();
        assert_eq!((hidden.kind(), hidden.message()), (made_up.kind(), made_up.message()));
        assert_eq!(hidden.kind(), "not_found");
    }


    #[test]
    fn a_page_nobody_has_open_is_exported_as_it_was_saved() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let runbook = page(&core, &grace, &area_id, None, "Runbook", "Restart the server.");
        core.save_changed_pages().unwrap();
        core.live().forget(&runbook);

        let files = export_area(&core, &grace, &area_id);

        assert!(files["Runbook.md"].ends_with("---\n\nRestart the server.\n"));
    }

}
