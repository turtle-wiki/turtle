//! Reading a ZIP of Markdown files, as Turtle exports them or from anywhere
//! else, and the report on what did not come across (`report`).

use super::{Archive, Bundle, Imported, Incoming, IncomingAttachment, Problem, Progress, Target};
use crate::model::{Block, Inline, Marks};
use crate::ops::area_marks;
use crate::ops::comment_file::{self, IncomingComments};
use crate::ops::tree::Kind;
use crate::ops::{Core, OpError, Principal};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Read;

mod report;

/// A ZIP of Markdown files as it was read: what to create, and what of it
/// will not come across as it was, beside the files that cannot be read.
pub(super) struct ReadZip {
    bundle: Bundle,
    /// Each file that is neither a Page nor an Attachment, by its path.
    left_out: Vec<String>,
    /// What to look at on each Page that needs it, by the Page's key.
    on_pages: HashMap<String, OnPage>,
    /// The Area's mark, as an Export holds it at its top.
    area_mark: Option<Vec<u8>>,
}

/// What on a Page does not come across as it should.
#[derive(Default)]
struct OnPage {
    /// Each link and image whose address leads to no file in the ZIP, in
    /// the order they come, once each.
    nowhere: Vec<Nowhere>,
    /// Whether it holds HTML Turtle does not read, kept as visible text.
    html_kept: bool,
}

impl OnPage {
    fn needs_checking(&self) -> bool {
        !self.nowhere.is_empty() || self.html_kept
    }
}

/// A link or image whose relative address leads to no file in the ZIP.
#[derive(Clone, PartialEq, Eq)]
struct Nowhere {
    address: String,
    image: bool,
}

/// Creates what was read, then, if anything did not come across, the
/// report on it as a Page beside it.
pub(super) fn write(
    core: &Core,
    principal: &Principal,
    area_id: &str,
    parent_id: Option<&str>,
    read: ReadZip,
    import_id: &str,
    progress: Progress,
) -> Result<Imported, OpError> {
    let ReadZip { bundle, left_out, mut on_pages, area_mark } = read;
    let mut to_check = Vec::new();
    pages_to_check(&bundle.entries, &mut Vec::new(), &mut on_pages, &mut to_check);
    let written = super::write_bundle(core, principal, area_id, parent_id, bundle, import_id, progress)?;
    let mut imported = written.imported;
    // The mark is the Area's, so it comes along only into the top of one.
    if let (None, Some(content)) = (parent_id, area_mark) {
        let told = area_marks::imported(core, principal, area_id, &content).unwrap_or_else(|error| {
            eprintln!("taking the Area's mark from an import failed: {error:?}");
            vec!["Turtle could not take the Area's mark from it, so the mark was left as it is.".into()]
        });
        imported.problems.extend(told.into_iter().map(|message| Problem::new(area_marks::FILE_NAME, message)));
    }
    let not_across = std::mem::take(&mut imported.problems);
    let pages: Vec<report::Checked> = to_check
        .into_iter()
        .filter_map(|(key, path, on_page)| Some(report::Checked { key: key.clone(), page_id: written.pages.get(&key)?.clone(), path, on_page }))
        .collect();
    let mut problems = not_across.clone();
    problems.extend(left_out.iter().map(|path| {
        Problem::new(path.clone(), "It is not Markdown, no Page links to it and it is in no Page's _attachments directory, so it was left out.")
    }));
    for page in &pages {
        problems.extend(page.on_page.nowhere.iter().map(|nowhere| Problem::new(page.key.clone(), nowhere.told())));
    }
    if not_across.is_empty() && left_out.is_empty() && pages.is_empty() {
        imported.problems = problems;
        return Ok(imported);
    }
    let date = super::record::date_of(core.now());
    let came_across = report::CameAcross::count(&imported.entries, written.attachments);
    let markdown = report::markdown(&came_across, &pages, &not_across, &left_out, &date);
    imported.problems = problems;
    let entry = crate::ops::tree::NewEntry { area_id: area_id.into(), parent_id: parent_id.map(Into::into), title: report::title(&date) };
    super::write_report(core, principal, import_id, entry, markdown, &mut imported)?;
    Ok(imported)
}

/// Takes what to check on each Page that needs it, in tree order, with the
/// titles above it, from the top down.
fn pages_to_check(entries: &[Incoming], above: &mut Vec<String>, on_pages: &mut HashMap<String, OnPage>, to_check: &mut Vec<(String, Vec<String>, OnPage)>) {
    for entry in entries {
        if let Some(on_page) = on_pages.remove(&entry.key).filter(OnPage::needs_checking) {
            to_check.push((entry.key.clone(), above.clone(), on_page));
        }
        above.push(entry.title.clone());
        pages_to_check(&entry.children, above, on_pages, to_check);
        above.pop();
    }
}

impl Nowhere {
    /// What is wrong with it, as a sentence.
    fn told(&self) -> String {
        if self.image {
            format!("Its image {} leads to no file in the ZIP, so it shows nothing.", self.address)
        } else {
            format!("Its link to {} leads to no file in the ZIP, so it leads nowhere.", self.address)
        }
    }
}

/// Reads a ZIP of Markdown files. Only the Markdown is read here: every
/// other file stays in the ZIP, listed by its path, until it is attached.
pub(super) fn read(mut archive: Archive) -> Result<ReadZip, OpError> {
    let mut files = Files::new();
    let mut problems = Vec::new();
    // Markdown that was left out: a link to it is not one that leads nowhere.
    let mut unreadable = HashSet::new();
    for index in 0..archive.len() {
        let name = archive.name_for_index(index).and_then(Result::ok).map(|name| name.to_string()).unwrap_or_else(|| format!("file {}", index + 1));
        let mut content = Vec::new();
        let read = archive.by_index(index).and_then(|mut file| {
            if file.is_dir() {
                return Ok(None);
            }
            let path = file.name().unwrap_or_default().to_string();
            // Read with the Markdown, since a Page's Comments are written with its content.
            if (path.ends_with(".md") || holds_comments(&path) || path == area_marks::FILE_NAME) && !added_by_a_mac(&path) {
                file.read_to_end(&mut content)?;
            }
            Ok(Some(path))
        });
        let path = match read {
            Ok(Some(path)) if added_by_a_mac(&path) => continue,
            Ok(Some(path)) => path,
            Ok(None) => continue,
            Err(_) => {
                problems.push(Problem::new(name, "It could not be read from the ZIP, so it was left out."));
                continue;
            }
        };
        if path.ends_with(".md") && std::str::from_utf8(&content).is_err() {
            problems.push(Problem::new(path.clone(), "It is not Markdown in UTF-8, so it was left out."));
            unreadable.insert(path);
            continue;
        }
        files.insert(path, content);
    }
    let mut on_pages = HashMap::new();
    let mut entries = entries_in("", &files, &unreadable, &mut on_pages);
    let mut attached = HashSet::new();
    collect_attached(&entries, &mut attached);
    attach_linked(&mut entries, &mut attached);
    let mut taken = attached;
    collect_keys(&entries, &mut taken);
    let mut comments = BTreeMap::new();
    comments_of(&entries, &files, &unreadable, &mut comments, &mut problems, &mut taken);
    let area_mark = files.get(area_marks::FILE_NAME).cloned();
    taken.insert(area_marks::FILE_NAME.into());
    let left_out = files.keys().filter(|path| !taken.contains(*path)).cloned().collect();
    let bundle = Bundle { source: "a ZIP of Markdown files".into(), entries, problems, archive, comments };
    Ok(ReadZip { bundle, left_out, on_pages, area_mark })
}

/// Adds the key of each Page and Folder, which for one read from a file is
/// that file's path.
fn collect_keys(entries: &[Incoming], keys: &mut HashSet<String>) {
    for entry in entries {
        keys.insert(entry.key.clone());
        collect_keys(&entry.children, keys);
    }
}

/// Whether a file is named as the one an Export holds a Page's Comments in.
fn holds_comments(path: &str) -> bool {
    path.rsplit('/').next() == Some(comment_file::FILE_NAME)
}

/// Reads the Comments an Export holds for each Page: the file
/// `_comments.json` in the Page's directory. One that cannot be read is
/// told, and its Page comes in without Comments.
fn comments_of(
    entries: &[Incoming],
    files: &Files,
    unreadable: &HashSet<String>,
    comments: &mut BTreeMap<String, IncomingComments>,
    problems: &mut Vec<Problem>,
    taken: &mut HashSet<String>,
) {
    for entry in entries {
        comments_of(&entry.children, files, unreadable, comments, problems, taken);
        // A Page's key is its file's path, and its directory is named as the file without `.md`.
        let Some(directory) = entry.key.strip_suffix(".md").filter(|_| entry.kind == Kind::Page).map(|stem| format!("{stem}/")) else { continue };
        let path = format!("{directory}{}", comment_file::FILE_NAME);
        let Some(content) = files.get(&path) else { continue };
        taken.insert(path.clone());
        match comment_file::read(content) {
            Ok((mut threads, unread)) => {
                problems.extend(unread.into_iter().map(|message| Problem::new(path.clone(), message)));
                let mut links = HashMap::new();
                for comment in threads.iter_mut().flat_map(|thread| &mut thread.comments) {
                    // A link that leads to no file stays as it is written.
                    links.extend(links_in(&mut comment.content, &directory, files, unreadable).0);
                }
                comments.insert(entry.key.clone(), IncomingComments { path, links, threads });
            }
            Err(message) => problems.push(Problem::new(path, message)),
        }
    }
}

/// The files of a ZIP by path: a Markdown file with its content, any other
/// file with none, since it is read only once it is attached.
type Files = BTreeMap<String, Vec<u8>>;

/// Whether a file is one the Finder adds when it makes a ZIP, which holds
/// nothing of what was zipped.
fn added_by_a_mac(path: &str) -> bool {
    path.starts_with("__MACOSX/") || path.rsplit('/').next() == Some(".DS_Store")
}

fn collect_attached(entries: &[Incoming], attached: &mut HashSet<String>) {
    for entry in entries {
        attached.extend(entry.attachments.iter().map(|attachment| attachment.key.clone()));
        collect_attached(&entry.children, attached);
    }
}

/// Makes each file a Page links to, which is not an Attachment already,
/// an Attachment of the first Page in tree order that links to it.
fn attach_linked(entries: &mut [Incoming], attached: &mut HashSet<String>) {
    for entry in entries {
        let mut linked: Vec<&String> = entry
            .links
            .values()
            .filter_map(|target| match target {
                Target::Attachment(key) => Some(key),
                Target::Entry(_) | Target::Page(_) => None,
            })
            .collect();
        linked.sort();
        linked.dedup();
        let new: Vec<IncomingAttachment> = linked
            .into_iter()
            .filter(|key| attached.insert((*key).clone()))
            .map(|key| {
                let name = key.rsplit('/').next().unwrap_or(key).to_string();
                IncomingAttachment { key: key.clone(), name, path: key.clone() }
            })
            .collect();
        entry.attachments.extend(new);
        attach_linked(&mut entry.children, attached);
    }
}

/// The Pages and Folders in the directory `within`, given as a path ending
/// in `/`, or empty for the top. A Markdown file is a Page and a directory
/// of the same name holds what is beneath it; a directory without one is a
/// Folder.
fn entries_in(within: &str, files: &Files, unreadable: &HashSet<String>, on_pages: &mut HashMap<String, OnPage>) -> Vec<Incoming> {
    let mut names = BTreeSet::new();
    for path in files.keys() {
        let Some(rest) = path.strip_prefix(within) else { continue };
        // A Page's Attachments are its own, not Pages beneath it.
        if rest.starts_with(&format!("{ATTACHMENTS}/")) && files.contains_key(&format!("{}.md", within.trim_end_matches('/'))) {
            continue;
        }
        match rest.split_once('/') {
            // A directory without Markdown in it holds files for Pages to
            // refer to, not Pages.
            Some((directory, _)) if holds_markdown(&format!("{within}{directory}/"), files) => {
                names.insert(directory.to_string())
            }
            Some(_) => false,
            None => match rest.strip_suffix(".md") {
                Some(stem) => names.insert(stem.to_string()),
                None => false,
            },
        };
    }
    // Names come in order, so files without a position stay in name order
    // after those that have one.
    let mut placed: Vec<(Option<u64>, Incoming)> = names
        .into_iter()
        .map(|name| {
            let children = entries_in(&format!("{within}{name}/"), files, unreadable, on_pages);
            let Some(file) = files.get(&format!("{within}{name}.md")) else {
                let key = format!("{within}{name}/");
                let folder = Incoming { key, kind: Kind::Folder, title: name, id: None, content: Vec::new(), tags: Vec::new(), template: None, links: HashMap::new(), attachments: Vec::new(), children };
                return (None, folder);
            };
            let key = format!("{within}{name}.md");
            let text = String::from_utf8_lossy(file);
            let (frontmatter, body) = Frontmatter::split(&text);
            let kind = match frontmatter.scalar("kind") {
                Some("folder") => Kind::Folder,
                _ => Kind::Page,
            };
            let ((mut content, html_kept), tags) = match kind {
                Kind::Page => (crate::markdown::from_markdown_telling_html(body), frontmatter.list("tags")),
                Kind::Folder => ((Vec::new(), false), Vec::new()),
            };
            let (links, nowhere) = links_in(&mut content, within, files, unreadable);
            let on_page = OnPage { nowhere, html_kept };
            if on_page.needs_checking() {
                on_pages.insert(key.clone(), on_page);
            }
            let title = frontmatter.scalar("title").map_or_else(|| name.clone(), str::to_string);
            let position = frontmatter.scalar("position").and_then(|position| position.parse().ok());
            let attachments = match kind {
                Kind::Page => attachments_in(&format!("{within}{name}/{ATTACHMENTS}/"), files),
                Kind::Folder => Vec::new(),
            };
            let id = frontmatter.scalar("id").map(str::to_string);
            let template = frontmatter.scalar("template").map(str::to_string);
            (position, Incoming { key, kind, title, id, content, tags, template, links, attachments, children })
        })
        .collect();
    placed.sort_by_key(|(position, _)| (position.is_none(), *position));
    placed.into_iter().map(|(_, incoming)| incoming).collect()
}

/// The frontmatter of a Markdown file: the lines between a first line of
/// `---` and the next. Turtle writes its values as JSON, but files from
/// elsewhere carry YAML, so plain and single-quoted values, `[a, b]` lists
/// and lists of `- item` lines are read too. Keys it does not know are kept
/// and ignored.
#[derive(Default)]
struct Frontmatter(BTreeMap<String, Value>);

enum Value {
    Scalar(String),
    List(Vec<String>),
}

impl Frontmatter {
    /// The frontmatter of a file, and what follows it.
    fn split(text: &str) -> (Frontmatter, &str) {
        let Some(rest) = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n")) else {
            return (Frontmatter::default(), text);
        };
        let mut end = None;
        let mut offset = 0;
        for line in rest.split_inclusive('\n') {
            if line.trim_end() == "---" {
                end = Some((offset, offset + line.len()));
                break;
            }
            offset += line.len();
        }
        let Some((head_end, body_start)) = end else { return (Frontmatter::default(), text) };
        (Frontmatter::parse(&rest[..head_end]), &rest[body_start..])
    }

    fn parse(head: &str) -> Frontmatter {
        let mut values = BTreeMap::new();
        let mut list_of: Option<String> = None;
        for line in head.lines() {
            let trimmed = line.trim();
            if let (Some(key), Some(item)) = (&list_of, trimmed.strip_prefix("- ")) {
                if let Some(Value::List(items)) = values.get_mut(key) {
                    items.push(unquoted(item));
                }
                continue;
            }
            list_of = None;
            let Some((key, value)) = line.split_once(':') else { continue };
            let (key, value) = (key.trim().to_string(), value.trim());
            if value.is_empty() {
                values.insert(key.clone(), Value::List(Vec::new()));
                list_of = Some(key);
            } else if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                let items = serde_json::from_str::<Vec<String>>(value).unwrap_or_else(|_| {
                    inner.split(',').map(unquoted).filter(|item| !item.is_empty()).collect()
                });
                values.insert(key, Value::List(items));
            } else {
                values.insert(key, Value::Scalar(unquoted(value)));
            }
        }
        Frontmatter(values)
    }

    fn list(&self, key: &str) -> Vec<String> {
        match self.0.get(key) {
            Some(Value::List(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    fn scalar(&self, key: &str) -> Option<&str> {
        match self.0.get(key) {
            Some(Value::Scalar(value)) => Some(value),
            _ => None,
        }
    }
}

/// A YAML scalar without its quotes: JSON's double quotes, as Turtle writes
/// them, or single quotes, in which `''` stands for one.
fn unquoted(value: &str) -> String {
    let value = value.trim();
    if value.starts_with('"') {
        if let Ok(text) = serde_json::from_str::<String>(value) {
            return text;
        }
    }
    match value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        Some(inner) => inner.replace("''", "'"),
        None => value.to_string(),
    }
}

/// Whether there is a Markdown file somewhere in the directory `within`,
/// other than among a Page's Attachments.
fn holds_markdown(within: &str, files: &Files) -> bool {
    files.keys().any(|path| {
        path.strip_prefix(within)
            .is_some_and(|rest| rest.ends_with(".md") && !rest.split('/').any(|part| part == ATTACHMENTS))
    })
}

/// The directory in a Page's directory that holds its Attachments.
const ATTACHMENTS: &str = "_attachments";

/// The files directly in the directory `within`, as Attachments.
fn attachments_in(within: &str, files: &Files) -> Vec<IncomingAttachment> {
    files
        .keys()
        .filter_map(|path| {
            let name = path.strip_prefix(within).filter(|name| !name.contains('/'))?;
            Some(IncomingAttachment { key: path.clone(), name: name.to_string(), path: path.clone() })
        })
        .collect()
}

/// What the relative links in a file in the directory `within` point to
/// among the ZIP's files, by the address they are written with, and those
/// whose address leads to no file in it. A link to a file that could not
/// be read is neither: that file is told on its own.
fn links_in(content: &mut [Block], within: &str, files: &Files, unreadable: &HashSet<String>) -> (HashMap<String, Target>, Vec<Nowhere>) {
    let mut links = HashMap::new();
    let mut nowhere = Vec::new();
    crate::ops::export::for_each_inline(content, &mut |inline| {
        let (image, address) = match inline {
            Inline::Image { src, .. } => (true, src),
            Inline::Text { marks: Marks { link: Some(href), .. }, .. } => (false, href),
            _ => return,
        };
        let path = match resolve(within, address) {
            Resolved::NotChecked => return,
            Resolved::Path(path) if unreadable.contains(&path) => return,
            Resolved::Path(path) if files.contains_key(&path) => path,
            Resolved::Path(_) | Resolved::Outside => {
                let lost = Nowhere { address: address.clone(), image };
                if !nowhere.contains(&lost) {
                    nowhere.push(lost);
                }
                return;
            }
        };
        let target = if path.ends_with(".md") && !path.contains(&format!("/{ATTACHMENTS}/")) {
            Target::Entry(path)
        } else {
            Target::Attachment(path)
        };
        links.insert(address.clone(), target);
    });
    (links, nowhere)
}

/// Where an address in a file leads among the ZIP's files.
enum Resolved {
    /// It is not relative, such as one with a scheme, from the top of a
    /// site or an anchor alone, so it leads nowhere in the ZIP to look at.
    NotChecked,
    /// It climbs above the top of the ZIP.
    Outside,
    /// The path in the ZIP it leads to, which may hold no file.
    Path(String),
}

/// Where a relative address in a file in the directory `within` leads, its
/// path in the ZIP without what follows a `#`.
fn resolve(within: &str, address: &str) -> Resolved {
    let address = address.split('#').next().unwrap_or_default();
    let has_scheme = address.split_once(':').is_some_and(|(scheme, _)| !scheme.contains('/'));
    if address.is_empty() || has_scheme || address.starts_with('/') {
        return Resolved::NotChecked;
    }
    let mut parts: Vec<&str> = within.split('/').filter(|part| !part.is_empty()).collect();
    let decoded = percent_decoded(address);
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Resolved::Outside;
                }
            }
            part => parts.push(part),
        }
    }
    Resolved::Path(parts.join("/"))
}

/// The address with each `%` and two hex digits turned into the byte they
/// stand for, as the export encodes `%` and `#` in names.
fn percent_decoded(address: &str) -> String {
    let bytes = address.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}
