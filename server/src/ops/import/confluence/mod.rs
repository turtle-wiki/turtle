//! Importing a Confluence space from its export, and checking first how
//! much of it comes across.
//!
//! Confluence exports a space as a ZIP in one of two forms: XML, with
//! `entities.xml` holding every object of the space (`xml`), or CSV, with
//! one table per kind of object (`csv`). Both hold the attachments as
//! `attachments/<page ID>/<attachment ID>/<version>`, each version of each
//! file. Each is read into the same `Space`, and from there on the import
//! is the same: only what is current comes across, a page's latest version
//! and not its history, drafts or what is in Confluence's trash. Each
//! page's content is converted from Confluence's storage format (`storage`),
//! and what was found in it is tallied for the report (`coverage`).
//!
//! An export holds one space, and names what a link points at by space key
//! and title. So Turtle remembers which page each Page came from (`origin`):
//! a link to a page of a space imported before becomes a Page link, and one
//! to a page that was never imported leads to it in Confluence, if the
//! importer told where that is. Once a later import has brought that page
//! in, it turns such links in earlier imports into Page links (`linking`).

mod coverage;
mod csv;
mod dom;
mod entities;
mod linking;
mod origin;
mod report;
mod storage;
mod xml;

pub use coverage::Coverage;
pub use linking::LinkedEarlier;

use super::running::{self, ImportProgress};
use super::uploads::For;
use super::{check_target, open_taken, take_zip, too_large_to_attach, write_bundle, Archive, Bundle, Incoming, IncomingAttachment, Problem, ZipGiven, ZipTaken};
use crate::ops::tree::{Entry, Kind};
use crate::ops::{Catalogue, Core, OpError, OpResult, Principal};
use coverage::{NotImported, Tally, TooLarge};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(in crate::ops) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "check_confluence_import",
        "Reads a Confluence space exported as CSV or XML, a ZIP sent in base64 or uploaded before, and tells how much of it would come across into Turtle, without importing anything: how many pages, folders and attachments, each kind of element and macro found in the pages with how often, on which pages and what it becomes (exactly, approximately, as a placeholder naming it, or left out), the share of elements that come across exactly, what the space holds that is not imported, such as comments and page history, and which attachments are larger than this Turtle accepts, which whoever runs it can raise with TURTLE_MAX_ATTACHMENT_MB. Mentions are matched with the Members and Guests the caller may see, and links to pages that are not in the export with the Pages of earlier imports the caller may read. Give confluence_url as for import_confluence, so links are reported as the import would make them.",
        check_confluence_import,
    );
    catalogue.add(
        "import_confluence",
        "Imports a Confluence space exported as CSV or XML, a ZIP sent in base64 or uploaded before, into an Area or beneath one of its Pages or Folders: the page tree in order, folders as Folders, the content of each page's latest version, its attachments as Attachments, links between its pages as Page links, links to pages of a space imported before as Page links too, mentions of people as Mentions of the Members and Guests with the same e-mail address, and global labels as Tags. Info, note, tip and warning macros become Callouts, code macros code blocks and status macros Statuses; a macro Turtle does not know becomes a placeholder naming it, followed by what it held. A link to a page that was never imported leads to that page in Confluence if confluence_url gives the address of the Confluence the space was exported from, and otherwise keeps only its text. Once its Pages are created, it turns the links to Confluence that earlier imports from Confluence kept to the pages of this space into Page links, in each Page of theirs the caller may change, with one Version per Page; so spaces that link to each other, imported one after another with confluence_url, end up linked both ways. earlier_links tells how many links in how many Pages, and how many Pages were skipped because the caller may not change them. Comments, page history, drafts, permissions and personal labels are not imported. Answers with what was created, each file that did not come across, and the same report check_confluence_import gives. Needs the Write Role.",
        import_confluence,
    );
    catalogue.add(
        "start_import_confluence",
        "Starts what import_confluence does and answers at once, before anything is read, with the import's ID; get_import_progress then tells how far it has got, the report on the space as soon as it is read, and, once it is done, what was created and what did not come across. Meant for whole spaces, which take a while to bring in. Needs the Write Role.",
        start_import_confluence,
    );
}

/// A Confluence space exported as CSV or XML.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ConfluenceExport {
    #[serde(flatten)]
    pub zip: ZipGiven,
    /// The address of the Confluence the space was exported from, as for
    /// import_confluence, to report links as the import would make them.
    #[serde(default)]
    pub confluence_url: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ToImportFromConfluence {
    pub area_id: String,
    /// The Page or Folder to import beneath; the top of the Area if absent.
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(flatten)]
    pub zip: ZipGiven,
    /// The address of the Confluence the space was exported from, such as
    /// `https://example.atlassian.net/wiki` on Confluence Cloud, where it
    /// ends in `/wiki`, or `https://confluence.example.com` on Data Center.
    /// The export does not hold it. With it, a link to a page that is not
    /// imported leads to that page in Confluence; without it, such a link
    /// keeps only its text.
    #[serde(default)]
    pub confluence_url: Option<String>,
}

/// What an import from Confluence created, and how much came across.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ImportedFromConfluence {
    /// The import as list_imports names it, to undo it with undo_import.
    pub import_id: String,
    /// The Pages and Folders created at the top of the import, with what is
    /// beneath them; the report Page is apart.
    pub entries: Vec<Entry>,
    /// The Page holding the report on the import, beside what was imported;
    /// absent if it could not be created, which `problems` then tells.
    pub report_page_id: Option<String>,
    /// Each page or attachment that did not come across, or not whole, with
    /// the reason.
    pub problems: Vec<super::Problem>,
    /// How much of the space came across.
    pub coverage: Coverage,
    /// The links that Pages of earlier imports from Confluence kept to the
    /// pages of this space, which are now Page links to its Pages.
    pub earlier_links: LinkedEarlier,
}

pub fn check_confluence_import(core: &Core, principal: &Principal, input: ConfluenceExport) -> OpResult<Coverage> {
    crate::ops::areas::signed_in(principal)?;
    let confluence_url = confluence_url(input.confluence_url)?;
    // The upload stays after a check, to be imported.
    Ok(read_export(core, principal, input.zip, For::Checking, confluence_url)?.coverage.into())
}

pub fn import_confluence(core: &Core, principal: &Principal, input: ToImportFromConfluence) -> OpResult<ImportedFromConfluence> {
    // Access is checked before the ZIP is read, so a refused import reads nothing.
    check_target(core, principal, &input.area_id, input.parent_id.as_deref())?;
    let confluence_url = confluence_url(input.confluence_url)?;
    let read = read_export(core, principal, input.zip, For::Importing, confluence_url)?;
    let coverage = read.coverage.clone();
    let import_id = super::record::new_id()?;
    let (imported, earlier_links) = write(core, principal, &input.area_id, input.parent_id.as_deref(), read, &import_id, &|_| {})?;
    Ok(ImportedFromConfluence { import_id, entries: imported.entries, report_page_id: imported.report_page_id, problems: imported.problems, coverage, earlier_links }.into())
}

pub fn start_import_confluence(core: &Core, principal: &Principal, input: ToImportFromConfluence) -> OpResult<ImportProgress> {
    // A refused import is refused at once, not once it is running.
    check_target(core, principal, &input.area_id, input.parent_id.as_deref())?;
    let confluence_url = confluence_url(input.confluence_url)?;
    let zip = take_zip(core, principal, input.zip, For::Importing)?;
    running::start(core, principal, move |core, principal, following| {
        let read = read_taken(core, principal, zip, confluence_url)?;
        following.read(&read.coverage);
        let step = |step| following.step(step);
        Ok(write(core, principal, &input.area_id, input.parent_id.as_deref(), read, following.import_id(), &step)?.0)
    })
}

/// The address of the Confluence a space was exported from, as the importer
/// gave it, without a slash at its end; nothing if they gave none. It is the
/// start of every link kept to Confluence, so anything but the address of a
/// site, or of a path on one, is refused.
fn confluence_url(given: Option<String>) -> Result<Option<String>, OpError> {
    let Some(given) = given.map(|given| given.trim().to_string()).filter(|given| !given.is_empty()) else { return Ok(None) };
    let lower = given.to_ascii_lowercase();
    let host_onwards = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    let host = host_onwards.map(|rest| rest.split('/').next().unwrap_or_default());
    let plain = !given.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '?' | '#'));
    if !plain || host.is_none_or(str::is_empty) {
        return Err(OpError::InvalidInput(
            "Give the address of your Confluence as its web address, such as https://example.atlassian.net/wiki, or leave it out.".into(),
        ));
    }
    Ok(Some(given.trim_end_matches('/').to_string()))
}

/// Creates what was read, points the links earlier imports kept to it at
/// it, then writes the report on it as a Page beside it.
fn write(
    core: &Core,
    principal: &Principal,
    area_id: &str,
    parent_id: Option<&str>,
    read: ReadExport,
    import_id: &str,
    progress: super::Progress,
) -> Result<(super::Imported, LinkedEarlier), OpError> {
    let ReadExport { bundle, coverage, space_key, found } = read;
    let written = write_bundle(core, principal, area_id, parent_id, bundle, import_id, progress)?;
    let mut pages = Vec::new();
    let mut imported = written.imported;
    // The Page each page became, by its title, for links of earlier imports to point at.
    let mut by_title = HashMap::new();
    for found in found {
        let Some(page_id) = written.pages.get(&found.key) else { continue };
        // The Page is there: one whose origin cannot be kept is told, and the rest goes on.
        if let Err(error) = origin::record(core, import_id, page_id, &space_key, &found.origin) {
            eprintln!("keeping where imported Page {page_id} came from failed: {error:?}");
            imported.problems.push(super::Problem::new(found.key.clone(), "Turtle could not keep which Confluence page it came from, so a later import cannot point links at it."));
        }
        by_title.entry(found.origin.title.clone()).or_insert_with(|| page_id.clone());
        pages.push(report::Checked { page_id: page_id.clone(), path: found.path, tally: found.tally });
    }
    let linked = linking::link_earlier(core, principal, import_id, &space_key, &by_title, progress, &mut imported.problems);
    let date = super::record::date_of(core.now());
    let markdown = report::markdown(&coverage, &pages, &linked, &imported.problems, &date);
    let entry = crate::ops::tree::NewEntry { area_id: area_id.into(), parent_id: parent_id.map(Into::into), title: report::title(&coverage, &date) };
    super::write_report(core, principal, import_id, entry, markdown, &mut imported)?;
    Ok((imported, linked))
}

/// What one page's content held, and where the page is, for the report.
struct FoundOnPage {
    /// The page's key in the Bundle.
    key: String,
    /// The page as Confluence knows it.
    origin: origin::Origin,
    /// The titles of the pages and folders above it, from the top down.
    path: Vec<String>,
    tally: Tally,
}

/// A space read from its export: what to create, and the report on it.
struct ReadExport {
    bundle: Bundle,
    coverage: Coverage,
    /// The space's key in Confluence.
    space_key: String,
    /// What each page's content held, in the order the pages were read.
    found: Vec<FoundOnPage>,
}

fn read_export(core: &Core, principal: &Principal, zip: ZipGiven, purpose: For, confluence_url: Option<String>) -> Result<ReadExport, OpError> {
    read_taken(core, principal, take_zip(core, principal, zip, purpose)?, confluence_url)
}

/// Reads the space from an export that was taken. `confluence_url` is where
/// its Confluence is, if the importer told.
fn read_taken(core: &Core, principal: &Principal, zip: ZipTaken, confluence_url: Option<String>) -> Result<ReadExport, OpError> {
    // Whom a mention can name: the Members and Guests the importer may see,
    // by e-mail address in lower case.
    let people_in_turtle: HashMap<String, String> = crate::ops::profiles::list_profiles(core, principal, crate::ops::accounts::Nothing {})?
        .output
        .profiles
        .into_iter()
        .map(|profile| (profile.email.to_lowercase(), profile.id))
        .collect();
    let mut archive = open_taken(core, zip)?;
    let (space, prefix) = match export_in(&archive)? {
        Export::Xml(prefix) => (xml::read(&mut archive, &prefix)?, prefix),
        Export::Csv(prefix) => (csv::read(&mut archive, &prefix)?, prefix),
    };
    // What the space's content can point at outside the space.
    let outside = storage::Lookup { people_in_turtle, earlier: origin::earlier(core, principal)?, confluence_url, ..storage::Lookup::default() };
    Ok(space.into_bundle(core, outside, archive, &prefix))
}

/// Which form an export is in, and where in the ZIP it lies: at the top,
/// or in a directory if the ZIP was made again around it.
enum Export {
    Xml(String),
    Csv(String),
}

fn export_in(archive: &Archive) -> Result<Export, OpError> {
    let names: Vec<String> = archive.file_names().filter_map(Result::ok).map(|name| name.into_owned()).collect();
    let prefix_of = |file: &str| {
        names
            .iter()
            .filter_map(|name| name.as_str().strip_suffix(file).filter(|prefix| prefix.is_empty() || prefix.ends_with('/')))
            .min_by_key(|prefix| prefix.len())
            .map(str::to_string)
    };
    if let Some(prefix) = prefix_of("entities.xml") {
        return Ok(Export::Xml(prefix));
    }
    if let Some(prefix) = prefix_of("content.csv.gz").or_else(|| prefix_of("content.csv")) {
        return Ok(Export::Csv(prefix));
    }
    Err(OpError::InvalidInput(
        "This ZIP is not a Confluence space export. In Confluence, export the space as CSV or XML and choose that ZIP.".into(),
    ))
}

/// The one space an export holds.
fn the_one_space<T>(spaces: &[T]) -> Result<&T, OpError> {
    match spaces {
        [space] => Ok(space),
        [] => Err(no_space()),
        _ => Err(several_spaces()),
    }
}

/// The marker of content in Confluence's storage format, the XHTML it has
/// written since version 4, among the kinds of content an export holds
/// (`bodyType` in XML, `bodytypeid` in CSV); older wiki markup has another.
const STORAGE_FORMAT: &str = "2";

fn no_space() -> OpError {
    OpError::InvalidInput("This export holds no space. In Confluence, export a space and choose that ZIP.".into())
}

fn several_spaces() -> OpError {
    OpError::InvalidInput("This export holds several spaces. In Confluence, export one space and choose that ZIP.".into())
}

/// A space as its export holds it, whatever the export's form: what is
/// imported, and how much is not.
struct Space {
    name: String,
    key: String,
    pages: Vec<Page>,
    attachments: Vec<Attachment>,
    /// The global labels of each page, by its ID.
    tags: HashMap<String, Vec<String>>,
    /// The name of each person, by their key.
    people: HashMap<String, String>,
    /// The e-mail address of each person whose export tells it, by their key.
    emails: HashMap<String, String>,
    not_imported: Unimported,
}

/// What a space holds that is not imported, as far as its export tells.
#[derive(Default)]
struct Unimported {
    comments: u32,
    earlier_versions_of_pages: u32,
    drafts: u32,
    archived_pages: u32,
    pages_in_trash: u32,
    earlier_versions_of_attachments: u32,
    personal_labels: u32,
    other_labels: u32,
    space_permissions: u32,
    page_restrictions: u32,
    blog_posts: u32,
    whiteboards: u32,
    databases: u32,
}

impl Unimported {
    /// As the report lists it; what the space holds none of is left out there.
    fn listed(self) -> Vec<NotImported> {
        [
            ("Comments", self.comments),
            ("Earlier versions of pages", self.earlier_versions_of_pages),
            ("Drafts", self.drafts),
            ("Archived pages", self.archived_pages),
            ("Pages in Confluence's trash", self.pages_in_trash),
            ("Earlier versions of attachments", self.earlier_versions_of_attachments),
            ("Personal labels", self.personal_labels),
            ("Team labels and other labels that are not global", self.other_labels),
            ("Space permissions", self.space_permissions),
            ("Page restrictions", self.page_restrictions),
            ("Blog posts", self.blog_posts),
            ("Whiteboards", self.whiteboards),
            ("Databases", self.databases),
        ]
        .into_iter()
        .map(|(what, count)| NotImported { what: what.into(), count })
        .collect()
    }
}

/// A page or folder of the space, in its latest version.
struct Page {
    id: String,
    title: String,
    parent: Option<String>,
    position: Option<i64>,
    kind: Kind,
    /// A page's content in the storage format; nothing for a folder, or for
    /// a page whose content is in another format or not in the export.
    storage: Option<String>,
}

struct Attachment {
    id: String,
    page_id: String,
    name: String,
    version: String,
}

/// A label on a page, as an export tells it.
struct Labelling<'a> {
    page_id: &'a str,
    name: &'a str,
    /// `global` for a label of the space, `my` for someone's own.
    namespace: &'a str,
}

/// The labels of a space: its global labels as each page's Tags, and how
/// many labels are not global and so not imported.
struct Labels {
    tags: HashMap<String, Vec<String>>,
    personal: u32,
    other: u32,
}

impl Labels {
    /// The labels of the pages and folders imported.
    fn of<'a>(labelled: impl Iterator<Item = Labelling<'a>>, imported: &HashSet<&str>) -> Labels {
        let mut labels = Labels { tags: HashMap::new(), personal: 0, other: 0 };
        for labelling in labelled.filter(|labelling| imported.contains(labelling.page_id)) {
            match labelling.namespace {
                "global" => labels.tags.entry(labelling.page_id.to_string()).or_default().push(labelling.name.to_string()),
                "my" => labels.personal += 1,
                _ => labels.other += 1,
            }
        }
        labels
    }
}

impl Space {
    /// `outside` holds what the content can point at outside the space.
    fn into_bundle(self, core: &Core, outside: storage::Lookup, mut archive: Archive, prefix: &str) -> ReadExport {
        let mut lookup = storage::Lookup { key: self.key.clone(), people: self.people.clone(), emails: self.emails.clone(), ..outside };
        // A page is known by its title, which is unique in a space, so
        // problems name it as people know it; the ID tells apart any two
        // the export holds with one title all the same.
        let mut keys: HashMap<&str, String> = HashMap::new();
        let mut keys_taken: HashSet<String> = HashSet::new();
        for page in &self.pages {
            let key = if keys_taken.contains(&page.title) { format!("{} ({})", page.title, page.id) } else { page.title.clone() };
            keys_taken.insert(key.clone());
            keys.insert(&page.id, key);
            // A page and a folder may share a title; a link by title is to the page.
            if page.kind == Kind::Page || !lookup.titles.contains_key(&page.title) {
                lookup.titles.insert(page.title.clone(), page.id.clone());
            }
            if page.kind == Kind::Page {
                lookup.pages.insert(page.id.clone(), keys[page.id.as_str()].clone());
            }
        }
        let mut problems = Vec::new();
        let mut attachments: HashMap<String, Vec<IncomingAttachment>> = HashMap::new();
        let mut too_large = Vec::new();
        let versions = Versions::in_zip(&archive, prefix);
        for attachment in &self.attachments {
            let key = format!("{}/{}", keys[attachment.page_id.as_str()], attachment.name);
            match attachment_file(core, &mut archive, &versions, prefix, attachment) {
                // The file stays in the ZIP until it is attached.
                AttachmentFile::Found(path) => {
                    lookup.attachments.insert((attachment.page_id.clone(), attachment.name.clone()), attachment.id.clone());
                    lookup.attachment_keys.insert(attachment.id.clone(), key.clone());
                    attachments.entry(attachment.page_id.clone()).or_default().push(IncomingAttachment { key, name: attachment.name.clone(), path });
                }
                // Told before anything is created, rather than found once
                // the import comes to it.
                AttachmentFile::TooLarge { bytes, message } => {
                    too_large.push(TooLarge { file: key.clone(), bytes });
                    problems.push(Problem::new(key, message));
                }
                AttachmentFile::Missing => problems.push(Problem::new(key, "Its file is not in the export, so it was left out.")),
            }
        }
        let attachment_count = attachments.values().map(Vec::len).sum::<usize>() as u32;
        let mut found = Vec::new();
        let mut incoming: HashMap<String, Incoming> = HashMap::new();
        for page in &self.pages {
            let kind = page.kind;
            let mut entry = Incoming {
                key: keys[page.id.as_str()].clone(),
                kind,
                title: page.title.clone(),
                id: None,
                content: Vec::new(),
                tags: self.tags.get(&page.id).cloned().unwrap_or_default(),
                template: None,
                links: HashMap::new(),
                attachments: attachments.remove(&page.id).unwrap_or_default(),
                children: Vec::new(),
            };
            if kind == Kind::Page {
                let converted = page.storage.as_deref().and_then(|storage| storage::convert(storage, &page.id, &lookup));
                match converted {
                    Some(converted) => {
                        entry.content = converted.content;
                        entry.links = converted.links;
                        found.push((page.id.clone(), keys[page.id.as_str()].clone(), page.title.clone(), converted.found));
                    }
                    None => {
                        problems.push(Problem::new(keys[page.id.as_str()].clone(), "Its content could not be read, so the Page was created empty."));
                        let mut unread = Tally::default();
                        unread.add("unreadable page content");
                        found.push((page.id.clone(), keys[page.id.as_str()].clone(), page.title.clone(), unread));
                    }
                }
            }
            incoming.insert(page.id.clone(), entry);
        }
        let pages = self.pages.iter().filter(|page| page.kind == Kind::Page).count() as u32;
        let folders = self.pages.len() as u32 - pages;
        let entries = tree_of(&self.pages, &mut incoming);
        let by_title: Vec<(String, Tally)> = found.iter().map(|(_, _, title, tally)| (title.clone(), tally.clone())).collect();
        let source = format!("the Confluence space {}", self.name);
        let mut coverage = coverage::report(self.name, (pages, folders, attachment_count), &by_title, self.not_imported.listed());
        coverage.attachment_limit_bytes = core.attachment_limit();
        coverage.too_large = too_large;
        let parents: HashMap<&str, (&str, Option<&str>)> =
            self.pages.iter().map(|page| (page.id.as_str(), (page.title.as_str(), page.parent.as_deref()))).collect();
        let found = found
            .into_iter()
            .map(|(id, key, title, tally)| FoundOnPage { key, path: path_to(&parents, &id), tally, origin: origin::Origin { page_id: id, title } })
            .collect();
        ReadExport { bundle: Bundle { source, entries, problems, archive, comments: Default::default() }, coverage, space_key: self.key, found }
    }
}

/// What became of looking for an attachment's file in the ZIP.
enum AttachmentFile {
    /// It is there, under this name.
    Found(String),
    /// Larger than this Turtle accepts, so it is never read.
    TooLarge { bytes: u64, message: String },
    Missing,
}

/// The titles of the pages and folders above a page, from the top down,
/// given each one's title and parent by ID.
fn path_to(parents: &HashMap<&str, (&str, Option<&str>)>, id: &str) -> Vec<String> {
    let mut path = Vec::new();
    let mut at = parents.get(id).and_then(|(_, parent)| *parent);
    // A parent chain that loops back is cut, rather than followed forever.
    while let Some(parent) = at.filter(|_| path.len() < 200) {
        let Some((title, above)) = parents.get(parent) else { break };
        path.push(title.to_string());
        at = *above;
    }
    path.reverse();
    path
}

/// The highest version of each attachment the ZIP holds a file for, by the
/// attachment's directory: gathered once, for the attachments whose own
/// version has no file.
struct Versions(HashMap<String, u32>);

impl Versions {
    fn in_zip(archive: &Archive, prefix: &str) -> Versions {
        let mut highest: HashMap<String, u32> = HashMap::new();
        let within = format!("{prefix}attachments/");
        for name in archive.file_names().filter_map(Result::ok) {
            let Some((directory, version)) = name.strip_prefix(&within).and_then(|rest| rest.rsplit_once('/')) else { continue };
            let Ok(version) = version.parse::<u32>() else { continue };
            let known = highest.entry(directory.to_string()).or_default();
            *known = (*known).max(version);
        }
        Versions(highest)
    }
}

/// The file of an attachment's current version: as its version names it,
/// or else the highest version there is.
fn attachment_file(core: &Core, archive: &mut Archive, versions: &Versions, prefix: &str, attachment: &Attachment) -> AttachmentFile {
    let directory = format!("{}/{}", attachment.page_id, attachment.id);
    let exact = format!("{prefix}attachments/{directory}/{}", attachment.version);
    let name = if archive.index_for_name(&exact).is_some() {
        exact
    } else {
        match versions.0.get(&directory) {
            Some(version) => format!("{prefix}attachments/{directory}/{version}"),
            None => return AttachmentFile::Missing,
        }
    };
    let Ok(file) = archive.by_name(&name) else {
        return AttachmentFile::Missing;
    };
    // Told before anything is created, from the size the ZIP states.
    let bytes = file.size();
    drop(file);
    match too_large_to_attach(core, bytes) {
        Some(message) => AttachmentFile::TooLarge { bytes, message },
        None => AttachmentFile::Found(name),
    }
}

/// The pages as a tree, each beneath its parent in the order Confluence
/// shows them: by position, and those without one by title. A page whose
/// parent is not imported stands at the top.
fn tree_of(pages: &[Page], incoming: &mut HashMap<String, Incoming>) -> Vec<Incoming> {
    let ids: HashSet<&str> = pages.iter().map(|page| page.id.as_str()).collect();
    let mut children: HashMap<Option<&str>, Vec<&Page>> = HashMap::new();
    for page in pages {
        let parent = page.parent.as_deref().filter(|parent| ids.contains(parent) && *parent != page.id);
        children.entry(parent).or_default().push(page);
    }
    for siblings in children.values_mut() {
        siblings.sort_by(|a, b| {
            (a.position.is_none(), a.position, a.title.to_lowercase()).cmp(&(b.position.is_none(), b.position, b.title.to_lowercase()))
        });
    }
    fn build(parent: Option<&str>, children: &HashMap<Option<&str>, Vec<&Page>>, incoming: &mut HashMap<String, Incoming>, depth: usize) -> Vec<Incoming> {
        // A parent chain that loops back is cut, rather than followed forever.
        if depth > 200 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for page in children.get(&parent).map(Vec::as_slice).unwrap_or_default() {
            if let Some(mut entry) = incoming.remove(&page.id) {
                entry.children = build(Some(&page.id), children, incoming, depth + 1);
                out.push(entry);
            }
        }
        out
    }
    build(None, &children, incoming, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    /// Prints the report on a real export, named by the environment
    /// variable `CONFLUENCE_EXPORT`, without importing it. Exports hold
    /// people's data and stay out of the repository, so this runs only when
    /// asked: `CONFLUENCE_EXPORT=/path/to/space.zip scripts/cargo test
    /// --manifest-path server/Cargo.toml --bin turtle report_on_a_real_export
    /// -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn report_on_a_real_export() {
        let path = std::env::var("CONFLUENCE_EXPORT").expect("CONFLUENCE_EXPORT names the ZIP");
        let core = crate::ops::testing::fresh();
        let reader = crate::ops::testing::member(&core, "Reader", false);
        let read = read_export(&core, &reader, uploaded_from(&core, &reader, &path), For::Checking, None).unwrap();
        println!("{}", serde_json::to_string_pretty(&read.coverage).unwrap());
        for problem in &read.bundle.problems {
            println!("problem: {}: {}", problem.file, problem.message);
        }
    }

    /// The file at `path`, uploaded piece by piece as the HTTP API takes it.
    fn uploaded_from(core: &Core, by: &Principal, path: &str) -> ZipGiven {
        let mut file = std::fs::File::open(path).unwrap();
        let mut receiving = crate::ops::import::receive_upload(core, by, None).unwrap();
        let mut piece = vec![0; 1024 * 1024];
        loop {
            let read = std::io::Read::read(&mut file, &mut piece).unwrap();
            if read == 0 {
                break;
            }
            receiving.write(core, &piece[..read]).unwrap();
        }
        ZipGiven::uploaded(&receiving.finish(core).unwrap().upload_id)
    }

    /// Imports a real export, named by `CONFLUENCE_EXPORT`, into a fresh
    /// Turtle and prints how long each stage took and how much memory Turtle
    /// held by then: a way to try a large space. `scripts/measure-import.sh`
    /// runs it.
    #[test]
    #[ignore]
    fn import_a_real_export() {
        let path = std::env::var("CONFLUENCE_EXPORT").expect("CONFLUENCE_EXPORT names the ZIP");
        let started = std::time::Instant::now();
        let told = |what: &str| println!("{what} after {:.1?}, holding {}", started.elapsed(), memory_held());
        let mut core = crate::ops::testing::fresh();
        core.core.set_import_limit(u64::MAX);
        let writer = crate::ops::testing::member(&core, "Writer", false);
        let area_id = create_area(&core, &writer, NewArea { name: "Imported".into() }).unwrap().output.id;
        let zip = uploaded_from(&core, &writer, &path);
        told("uploaded");
        let read = read_export(&core, &writer, zip, For::Importing, None).unwrap();
        told(&format!("read {} Pages, {} Folders and {} Attachments", read.coverage.pages, read.coverage.folders, read.coverage.attachments));
        let stage = std::cell::Cell::new("");
        let step = |step| {
            let now = match step {
                super::super::Step::Creating { .. } => "began creating Pages and Folders",
                super::super::Step::Writing { .. } => "began writing the Pages' content",
                super::super::Step::Linking { .. } => "began linking earlier imports",
            };
            if stage.replace(now) != now {
                told(now);
            }
        };
        let (imported, _) = write(&core, &writer, &area_id, None, read, "i1", &step).unwrap();
        told(&format!("imported, with {} problems,", imported.problems.len()));
    }

    /// The memory this process holds, as `ps` tells it; unknown where there
    /// is no `ps`.
    fn memory_held() -> String {
        let told = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().ok();
        match told.and_then(|told| String::from_utf8_lossy(&told.stdout).trim().parse::<u64>().ok()) {
            Some(kilobytes) => format!("{} MB", kilobytes / 1024),
            None => "an unknown amount of memory".into(),
        }
    }

    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::attachments::list_attachments;
    use crate::ops::content::{get_page_markdown, OfPage};
    use crate::ops::testing::{fresh, member};
    use crate::ops::tree::{get_page, get_tree, PageId, TreeOfArea};
    use std::io::Write;

    const PAGES: &str = "com.atlassian.confluence.pages";

    fn space(id: &str, key: &str, name: &str) -> String {
        format!(r#"<object class="Space" package="com.atlassian.confluence.spaces"><id name="id">{id}</id><property name="name"><![CDATA[{name}]]></property><property name="key"><![CDATA[{key}]]></property></object>"#)
    }

    /// A page of the space, current unless `status` or `original` say otherwise.
    struct Page<'a> {
        id: &'a str,
        title: &'a str,
        parent: Option<&'a str>,
        position: Option<&'a str>,
        body: Option<&'a str>,
        status: &'a str,
        original: Option<&'a str>,
    }

    fn page(id: &'static str, title: &'static str, parent: Option<&'static str>, position: Option<&'static str>, body: Option<&'static str>) -> Page<'static> {
        Page { id, title, parent, position, body, status: "current", original: None }
    }

    impl Page<'_> {
        fn xml(&self) -> String {
            let pointing = |name: &str, id: &str| format!(r#"<property name="{name}" class="Page" package="{PAGES}"><id name="id">{id}</id></property>"#);
            let mut xml = format!(r#"<object class="Page" package="{PAGES}"><id name="id">{}</id><property name="title"><![CDATA[{}]]></property>"#, self.id, self.title);
            if let Some(body) = self.body {
                xml += &format!(r#"<collection name="bodyContents" class="java.util.Collection"><element class="BodyContent" package="com.atlassian.confluence.core"><id name="id">{body}</id></element></collection>"#);
            }
            xml += &format!(r#"<property name="contentStatus"><![CDATA[{}]]></property>"#, self.status);
            match self.original {
                Some(original) => xml += &format!(r#"<property name="originalVersionId">{original}</property>"#),
                None => xml += r#"<property name="originalVersionId"/>"#,
            }
            xml += r#"<property name="space" class="Space" package="com.atlassian.confluence.spaces"><id name="id">1</id></property>"#;
            if let Some(position) = self.position {
                xml += &format!(r#"<property name="position">{position}</property>"#);
            }
            if let Some(parent) = self.parent {
                xml += &pointing("parent", parent);
            }
            xml + "</object>"
        }
    }

    /// The content of a page in storage format, written as the export
    /// writes it inside CDATA.
    fn body(id: &str, page_id: &str, storage: &str) -> String {
        format!(
            r#"<object class="BodyContent" package="com.atlassian.confluence.core"><id name="id">{id}</id><property name="body"><![CDATA[{}]]></property><property name="content" class="Page" package="{PAGES}"><id name="id">{page_id}</id></property><property name="bodyType">2</property></object>"#,
            storage.replace("]]>", "]] >")
        )
    }

    fn attachment(id: &str, page_id: &str, title: &str, version: &str, original: Option<&str>) -> String {
        let original = original.map(|id| format!("<property name=\"originalVersionId\">{id}</property>")).unwrap_or_default();
        format!(
            r#"<object class="Attachment" package="{PAGES}"><id name="id">{id}</id><property name="title"><![CDATA[{title}]]></property><property name="version">{version}</property>{original}<property name="contentStatus"><![CDATA[current]]></property><property name="containerContent" class="Page" package="{PAGES}"><id name="id">{page_id}</id></property></object>"#
        )
    }

    fn label(id: &str, name: &str, namespace: &str, page_id: &str) -> String {
        format!(
            r#"<object class="Label" package="com.atlassian.confluence.labels"><id name="id">{id}</id><property name="name"><![CDATA[{name}]]></property><property name="namespace"><![CDATA[{namespace}]]></property></object><object class="Labelling" package="com.atlassian.confluence.labels"><id name="id">{id}0</id><property name="label" class="Label" package="com.atlassian.confluence.labels"><id name="id">{id}</id></property><property name="content" class="Page" package="{PAGES}"><id name="id">{page_id}</id></property></object>"#
        )
    }

    /// An XML export ZIP, in base64, of these objects and files.
    fn export(objects: &[String], files: &[(&str, &[u8])]) -> String {
        let entities = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<hibernate-generic datetime=\"2026-11-26 11:19:52.169\">\n{}\n</hibernate-generic>", objects.join("\n"));
        let mut all: Vec<(&str, &[u8])> = vec![("entities.xml", entities.as_bytes()), ("exportDescriptor.properties", b"exportType=space\n")];
        all.extend_from_slice(files);
        zip_of(&all)
    }

    /// A ZIP of these files, by path, in base64.
    fn zip_of(files: &[(&str, &[u8])]) -> String {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (path, content) in files {
            zip.start_file(*path, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        base64::engine::general_purpose::STANDARD.encode(zip.finish().unwrap().into_inner())
    }

    /// A space "Knowledge Base" (KB): the home page, beneath it the folder
    /// "Guides" holding "Set up" and "Deploy" in that order, and "Contact".
    /// "Deploy" shows an image attached to it and links to "Set up" and to
    /// "Guides"; it has an earlier version, an earlier version of its image
    /// and two labels, one personal. "Set up" has a label too long for a
    /// Tag. There is also a draft and a page in the trash.
    fn knowledge_base() -> String {
        let deploy = "<h1>Deploy</h1><p>First read <ac:link><ri:page ri:content-title=\"Set up\" /></ac:link> in <ac:link><ri:page ri:content-title=\"Guides\" /></ac:link>.</p>\
            <ac:image><ri:attachment ri:filename=\"flow.png\" /></ac:image>\
            <ac:structured-macro ac:name=\"toc\" />\
            <ac:structured-macro ac:name=\"code\"><ac:plain-text-body><![CDATA[a]]]]><![CDATA[></b]]></ac:plain-text-body></ac:structured-macro>";
        let mut old_deploy = page("21", "Deploy", Some("3"), Some("2"), Some("210"));
        old_deploy.original = Some("20");
        let mut draft = page("40", "Unfinished", Some("1"), None, Some("400"));
        draft.status = "draft";
        let mut trashed = page("41", "Old", Some("1"), None, Some("410"));
        trashed.status = "deleted";
        export(
            &[
                space("1", "KB", "Knowledge Base"),
                page("2", "Home", None, None, Some("200")).xml(),
                page("3", "Guides", Some("2"), Some("1"), None).xml(),
                page("20", "Deploy", Some("3"), Some("7"), Some("201")).xml(),
                page("30", "Set up", Some("3"), Some("5"), Some("300")).xml(),
                page("31", "Contact", Some("2"), Some("9"), Some("301")).xml(),
                old_deploy.xml(),
                draft.xml(),
                trashed.xml(),
                body("200", "2", "<p>Welcome</p>"),
                body("201", "20", deploy),
                body("210", "21", "<p>Old</p>"),
                body("300", "30", "<p>Install it.</p>"),
                body("301", "31", "<p>Ask <ac:link><ri:user ri:userkey=\"u1\" /></ac:link> or <ac:link><ri:user ri:userkey=\"u2\" /></ac:link>.</p>"),
                attachment("50", "20", "flow.png", "2", None),
                attachment("51", "20", "flow.png", "1", Some("50")),
                attachment("52", "20", "gone.pdf", "1", None),
                label("60", "runbook", "global", "20"),
                label("61", "favourite", "my", "20"),
                label("62", &"long".repeat(20), "global", "30"),
                // Confluence Cloud names a person by their e-mail address.
                r#"<object class="ConfluenceUserImpl" package="com.atlassian.confluence.user"><id name="key"><![CDATA[u1]]></id><property name="name"><![CDATA[Member-Grace@Example.org]]></property></object>"#.into(),
                r#"<object class="ConfluenceUserImpl" package="com.atlassian.confluence.user"><id name="key"><![CDATA[u2]]></id><property name="name"><![CDATA[ada@elsewhere.example]]></property></object>"#.into(),
            ],
            &[("attachments/20/50/1", b"old flow"), ("attachments/20/50/2", b"the flow")],
        )
    }

    /// A table of a CSV export with these columns and rows.
    fn table(columns: &[&str], rows: &[Vec<&str>]) -> Vec<u8> {
        let mut writer = ::csv::Writer::from_writer(Vec::new());
        writer.write_record(columns).unwrap();
        for row in rows {
            writer.write_record(row).unwrap();
        }
        writer.into_inner().unwrap()
    }

    fn gzipped(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    /// The space `knowledge_base` describes, exported as CSV: the same pages,
    /// a folder that is one, attachments, labels and earlier versions. One
    /// table is gzipped as its name says; the others are not, as Confluence
    /// often writes them.
    fn knowledge_base_csv() -> String {
        let deploy = "<h1>Deploy</h1><p>First read <ac:link><ri:page ri:content-title=\"Set up\" /></ac:link> in <ac:link><ri:page ri:content-title=\"Guides\" /></ac:link>.</p>\
            <ac:image><ri:attachment ri:filename=\"flow.png\" /></ac:image>\
            <ac:structured-macro ac:name=\"toc\" />\
            <ac:structured-macro ac:name=\"code\"><ac:plain-text-body><![CDATA[a]]]]><![CDATA[></b]]></ac:plain-text-body></ac:structured-macro>";
        let columns = ["contentid", "contenttype", "title", "version", "prevver", "content_status", "pageid", "spaceid", "child_position", "parentid"];
        let content = table(
            &columns,
            &[
                vec!["2", "PAGE", "Home", "1", "", "current", "", "1", "", ""],
                vec!["3", "FOLDER", "Guides", "1", "", "current", "", "1", "1", "2"],
                vec!["20", "PAGE", "Deploy", "2", "", "current", "", "1", "7", "3"],
                vec!["21", "PAGE", "Deploy", "1", "20", "current", "", "1", "2", "3"],
                vec!["30", "PAGE", "Set up", "1", "", "current", "", "1", "5", "3"],
                vec!["31", "PAGE", "Contact", "1", "", "current", "", "1", "9", "2"],
                vec!["40", "PAGE", "Unfinished", "1", "", "draft", "", "1", "", "2"],
                vec!["41", "PAGE", "Old", "1", "", "deleted", "", "1", "", "2"],
                vec!["50", "ATTACHMENT", "flow.png", "2", "", "current", "20", "1", "", ""],
                vec!["51", "ATTACHMENT", "flow.png", "1", "50", "current", "20", "1", "", ""],
                vec!["52", "ATTACHMENT", "gone.pdf", "1", "", "current", "20", "1", "", ""],
                vec!["70", "COMMENT", "", "1", "", "current", "31", "", "", ""],
            ],
        );
        let bodies = table(
            &["bodycontentid", "body", "contentid", "bodytypeid"],
            &[
                vec!["200", "<p>Welcome</p>", "2", "2"],
                vec!["201", deploy, "20", "2"],
                vec!["210", "<p>Old</p>", "21", "2"],
                vec!["300", "<p>Install it.</p>", "30", "2"],
                vec!["301", "<p>Ask <ac:link><ri:user ri:account-id=\"u1\" /></ac:link> or <ac:link><ri:user ri:account-id=\"u2\" /></ac:link>.</p>", "31", "2"],
            ],
        );
        let long = "long".repeat(20);
        let labels = table(&["labelid", "name", "owner", "namespace"], &[vec!["60", "runbook", "", "global"], vec!["61", "favourite", "u1", "my"], vec!["62", &long, "", "global"]]);
        let labellings = table(&["id", "labelid", "contentid"], &[vec!["600", "60", "20"], vec!["610", "61", "20"], vec!["620", "62", "30"]]);
        let spaces = table(&["spaceid", "spacename", "spacekey"], &[vec!["1", "Knowledge Base", "KB"]]);
        let users = table(&["user_key", "username"], &[vec!["u1", "u1"]]);
        zip_of(&[
            ("exportDescriptor.properties.gz", b"exportFormat=csv\nexportType=space\n"),
            ("spaces.csv.gz", &spaces),
            ("content.csv.gz", &gzipped(&content)),
            ("bodycontent.csv.gz", &bodies),
            ("label.csv.gz", &labels),
            ("content_label.csv.gz", &labellings),
            ("user_mapping.csv.gz", &users),
            ("attachments/20/50/1", b"old flow"),
            ("attachments/20/50/2", b"the flow"),
        ])
    }

    fn area(core: &Core, admin: &Principal, name: &str) -> String {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output.id
    }

    fn outline(core: &Core, reader: &Principal, area_id: &str) -> Vec<String> {
        fn walk(entries: &[Entry], depth: usize, out: &mut Vec<String>) {
            for entry in entries {
                let kind = if entry.kind == Kind::Folder { " (folder)" } else { "" };
                out.push(format!("{}{}{kind}", "  ".repeat(depth), entry.title));
                walk(&entry.children, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(&get_tree(core, reader, TreeOfArea { area_id: area_id.into() }).unwrap().output.entries, 0, &mut out);
        out
    }

    fn markdown_of(core: &Core, reader: &Principal, page_id: &str) -> String {
        get_page_markdown(core, reader, OfPage { page_id: page_id.into() }).unwrap().output.markdown
    }

    #[test]
    fn a_space_comes_across_with_its_tree_content_attachments_links_and_tags() {
        // Grace is a Member with the e-mail address Confluence names her by, in another case; Ada is none.
        the_knowledge_base_comes_across(knowledge_base(), "Ask [@Grace](turtle:member/member-grace) or @ada.\n");
    }

    #[test]
    fn a_check_leaves_an_uploaded_export_to_be_imported_and_the_import_uses_it_up() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let zip = base64::engine::general_purpose::STANDARD.decode(knowledge_base()).unwrap();
        let upload_id = crate::ops::import::uploads::uploaded(&core, &grace, &zip);
        let uploaded = || ZipGiven::uploaded(&upload_id);

        let checked = check_confluence_import(&core, &grace, ConfluenceExport { zip: uploaded(), confluence_url: None }).unwrap().output;
        let imported = import_confluence(&core, &grace, ToImportFromConfluence { area_id: area_id.clone(), parent_id: None, zip: uploaded(), confluence_url: None }).unwrap().output;
        let again = check_confluence_import(&core, &grace, ConfluenceExport { zip: uploaded(), confluence_url: None }).unwrap_err();

        assert_eq!((checked.pages, checked.attachments), (4, 1));
        assert_eq!(outline(&core, &grace, &area_id)[..2], ["Home", "  Guides (folder)"]);
        // The attachment's file was read from the upload when it was attached.
        let deploy = &imported.entries[0].children[0].children.iter().find(|entry| entry.title == "Deploy").unwrap().id;
        assert_eq!(list_attachments(&core, &grace, PageId { id: deploy.clone() }).unwrap().output.attachments[0].name, "flow.png");
        assert_eq!(again.kind(), "not_found");
    }

    #[test]
    fn an_attachment_whose_version_has_no_file_takes_the_latest_file_there_is() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        // The page says version 3 of the file; the export holds 1 and 2.
        let content = export(
            &[
                space("1", "KB", "Knowledge Base"),
                page("2", "Home", None, None, Some("200")).xml(),
                body("200", "2", "<p>Welcome</p>"),
                attachment("50", "2", "flow.png", "3", None),
            ],
            &[("attachments/2/50/1", b"old flow"), ("attachments/2/50/2", b"the flow"), ("attachments/2/5/9", b"another")],
        );

        let imported = import_confluence(&core, &grace, ToImportFromConfluence { area_id, parent_id: None, zip: ZipGiven::sent(content), confluence_url: None }).unwrap().output;

        let attached = list_attachments(&core, &grace, PageId { id: imported.entries[0].id.clone() }).unwrap().output.attachments;
        assert_eq!((attached[0].name.as_str(), attached[0].size), ("flow.png", 8));
        assert!(imported.problems.is_empty(), "{:?}", imported.problems);
    }

    #[test]
    fn a_space_exported_as_csv_comes_across_as_the_same_space_exported_as_xml() {
        // Confluence Cloud's CSV export holds no names of people, only their account IDs.
        the_knowledge_base_comes_across(knowledge_base_csv(), "Ask @someone in Confluence or @someone in Confluence.\n");
    }

    /// Imports the space `knowledge_base` describes, in either form, and
    /// finds what it holds; the mention on "Contact" reads as `contact`.
    fn the_knowledge_base_comes_across(content: String, contact: &str) {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Wiki");

        let imported = import_confluence(&core, &grace, ToImportFromConfluence { area_id: area_id.clone(), parent_id: None, zip: ZipGiven::sent(content), confluence_url: None })
            .unwrap()
            .output;

        assert_eq!(outline(&core, &grace, &area_id), ["Home", "  Guides (folder)", "    Set up", "    Deploy", "  Contact", "Import report: Knowledge Base (2023-11-14)"]);
        let home = &imported.entries[0];
        let (set_up, deploy) = (&home.children[0].children[0].id, &home.children[0].children[1].id);
        let flow = &list_attachments(&core, &grace, PageId { id: deploy.clone() }).unwrap().output.attachments;
        assert_eq!(flow.iter().map(|attachment| attachment.name.as_str()).collect::<Vec<_>>(), ["flow.png"]);
        assert_eq!(
            markdown_of(&core, &grace, deploy),
            format!("# Deploy\n\nFirst read [Set up](turtle:{set_up}) in Guides.\n\n![](<{}>)\n\n:confluence.toc[toc]\n\n```\na]]></b\n```\n", flow[0].url)
        );
        assert_eq!(markdown_of(&core, &grace, &home.children[1].id), contact);
        assert_eq!(get_page(&core, &grace, PageId { id: deploy.clone() }).unwrap().output.tags, ["runbook"]);
        let problems: Vec<_> = imported.problems.iter().map(|problem| (problem.file.as_str(), problem.message.as_str())).collect();
        assert_eq!(problems[0], ("Deploy/gone.pdf", "Its file is not in the export, so it was left out."));
        assert_eq!(problems[1].0, "Set up");
        assert!(problems[1].1.starts_with("Its Tag \"longlong"), "{}", problems[1].1);
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn the_report_is_a_page_beside_the_import_listing_the_pages_to_check_and_stays_marked_once_the_import_is_undone() {
        use crate::ops::import::record::{list_imports, undo_import, ImportToUndo, ImportsOfArea};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Wiki");

        let imported = import_confluence(&core, &grace, ToImportFromConfluence { area_id: area_id.clone(), parent_id: None, zip: ZipGiven::sent(knowledge_base()), confluence_url: None })
            .unwrap()
            .output;

        let home = &imported.entries[0];
        let (deploy, contact) = (&home.children[0].children[1].id, &home.children[1].id);
        let report = markdown_of(&core, &grace, imported.report_page_id.as_deref().unwrap());
        assert!(report.starts_with("This Page tells how the Confluence space **Knowledge Base** came across when it was imported on 2023-11-14. To undo the import, choose **Imports** in the menu of this Area."), "{report}");
        let to_check: Vec<&str> = report.lines().filter(|line| line.starts_with("- [ ]")).collect();
        assert_eq!(
            to_check,
            [
                format!("- [ ] [Deploy](turtle:{deploy}) (in Home › Guides): Placeholders: toc macro. Approximately: link to a folder."),
                format!("- [ ] [Contact](turtle:{contact}) (in Home): Approximately: mention."),
            ]
        );
        assert!(report.contains("- Deploy/gone.pdf: Its file is not in the export, so it was left out."), "{report}");
        let listed = list_imports(&core, &grace, ImportsOfArea { area_id: area_id.clone() }).unwrap().output.imports;
        assert_eq!(listed[0].source, "the Confluence space Knowledge Base");
        let report_page_id = imported.report_page_id.unwrap();
        assert_eq!(listed[0].report_page_id.as_deref(), Some(report_page_id.as_str()));

        undo_import(&core, &grace, ImportToUndo { import_id: imported.import_id }).unwrap();

        assert_eq!(outline(&core, &grace, &area_id), ["Import report: Knowledge Base (2023-11-14)"]);
        assert!(markdown_of(&core, &grace, &report_page_id).starts_with("> [!WARNING]\n> This import was undone on 2023-11-14."));
    }

    #[test]
    fn the_report_tells_how_much_comes_across_and_what_is_not_imported() {
        let core = fresh();
        let grace = member(&core, "Grace", false);

        let coverage = check_confluence_import(&core, &grace, ConfluenceExport { zip: ZipGiven::sent(knowledge_base()), confluence_url: None }).unwrap().output;

        assert_eq!(coverage.space, "Knowledge Base");
        assert_eq!((coverage.pages, coverage.folders, coverage.attachments), (4, 1, 1));
        // Home, Set up and Contact hold only paragraphs; Deploy holds a placeholder, and Contact a mention.
        assert_eq!(coverage.exact_pages, 2);
        let found: Vec<_> = coverage.elements.iter().map(|found| (found.name.as_str(), found.outcome, found.count)).collect();
        assert_eq!(
            found,
            [
                ("toc macro", coverage::Outcome::Placeholder, 1),
                ("link to a folder", coverage::Outcome::Approximate, 1),
                ("mention", coverage::Outcome::Approximate, 1),
                ("paragraph", coverage::Outcome::Exact, 4),
                ("code macro", coverage::Outcome::Exact, 1),
                ("heading", coverage::Outcome::Exact, 1),
                ("image", coverage::Outcome::Exact, 1),
                ("link to a page", coverage::Outcome::Exact, 1),
                ("mention of a Member or Guest", coverage::Outcome::Exact, 1),
            ]
        );
        assert_eq!(coverage.elements[0].pages, ["Deploy"]);
        // 9 of 12 elements exactly, 11 of 12 exactly or approximately.
        assert_eq!((coverage.exact_percent, coverage.kept_percent), (75, 91));
        let not_imported: Vec<_> = coverage.not_imported.iter().map(|item| (item.what.as_str(), item.count)).collect();
        assert_eq!(
            not_imported,
            [("Earlier versions of pages", 1), ("Drafts", 1), ("Pages in Confluence's trash", 1), ("Earlier versions of attachments", 1), ("Personal labels", 1)]
        );
    }

    #[test]
    fn the_report_on_a_csv_export_tells_what_it_holds_that_is_not_imported() {
        let core = fresh();
        let grace = member(&core, "Grace", false);

        let coverage = check_confluence_import(&core, &grace, ConfluenceExport { zip: ZipGiven::sent(knowledge_base_csv()), confluence_url: None }).unwrap().output;

        assert_eq!((coverage.space.as_str(), coverage.pages, coverage.folders, coverage.attachments), ("Knowledge Base", 4, 1, 1));
        let not_imported: Vec<_> = coverage.not_imported.iter().map(|item| (item.what.as_str(), item.count)).collect();
        assert_eq!(
            not_imported,
            [
                ("Comments", 1),
                ("Earlier versions of pages", 1),
                ("Drafts", 1),
                ("Pages in Confluence's trash", 1),
                ("Earlier versions of attachments", 1),
                ("Personal labels", 1)
            ]
        );
    }

    #[test]
    fn a_page_a_csv_export_holds_no_content_for_comes_in_as_an_empty_page_not_a_folder() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Wiki");
        let columns = ["contentid", "contenttype", "title", "content_status", "spaceid"];
        let content = zip_of(&[
            ("spaces.csv.gz", &table(&["spaceid", "spacename", "spacekey"], &[vec!["1", "KB", "KB"]])),
            ("content.csv.gz", &table(&columns, &[vec!["2", "PAGE", "Empty", "current", "1"]])),
            ("bodycontent.csv.gz", &table(&["body", "contentid", "bodytypeid"], &[])),
        ]);

        let imported = import_confluence(&core, &grace, ToImportFromConfluence { area_id: area_id.clone(), parent_id: None, zip: ZipGiven::sent(content), confluence_url: None }).unwrap().output;

        assert_eq!(outline(&core, &grace, &area_id), ["Empty", "Import report: KB (2023-11-14)"]);
        assert!(imported.problems.is_empty(), "{:?}", imported.problems);
    }

    #[test]
    fn a_link_by_title_goes_to_the_page_where_a_folder_shares_it_and_content_in_the_storage_format_wins() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Wiki");
        let columns = ["contentid", "contenttype", "title", "content_status", "spaceid", "child_position"];
        let link = "<p>See <ac:link><ri:page ri:content-title=\"Notes\" /></ac:link>.</p>";
        let content = zip_of(&[
            ("spaces.csv.gz", &table(&["spaceid", "spacename", "spacekey"], &[vec!["1", "KB", "KB"]])),
            (
                "content.csv.gz",
                &table(&columns, &[vec!["2", "PAGE", "Home", "current", "1", "1"], vec!["3", "PAGE", "Notes", "current", "1", "2"], vec!["4", "FOLDER", "Notes", "current", "1", "3"]]),
            ),
            ("bodycontent.csv.gz", &table(&["body", "contentid", "bodytypeid"], &[vec!["h1. Wiki markup", "2", "0"], vec![link, "2", "2"], vec!["", "3", "2"]])),
        ]);

        let imported = import_confluence(&core, &grace, ToImportFromConfluence { area_id: area_id.clone(), parent_id: None, zip: ZipGiven::sent(content), confluence_url: None }).unwrap().output;

        let (home, notes) = (&imported.entries[0].id, &imported.entries[1].id);
        assert_eq!(markdown_of(&core, &grace, home), format!("See [Notes](turtle:{notes}).\n"));
    }

    #[test]
    fn a_check_imports_nothing_and_needs_no_role() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace, "Wiki");

        check_confluence_import(&core, &ken, ConfluenceExport { zip: ZipGiven::sent(knowledge_base()), confluence_url: None }).unwrap();

        assert!(outline(&core, &grace, &area_id).is_empty());
    }

    #[test]
    fn the_report_names_up_front_each_attachment_larger_than_this_turtle_accepts_and_the_import_leaves_it_out() {
        let mut core = fresh();
        // "the flow", the current version of Deploy's image, is 8 bytes.
        core.core.set_attachment_limit(5);
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Wiki");

        let coverage = check_confluence_import(&core, &grace, ConfluenceExport { zip: ZipGiven::sent(knowledge_base()), confluence_url: None }).unwrap().output;
        let imported = import_confluence(&core, &grace, ToImportFromConfluence { area_id, parent_id: None, zip: ZipGiven::sent(knowledge_base()), confluence_url: None })
            .unwrap()
            .output;

        assert_eq!(coverage.too_large, [TooLarge { file: "Deploy/flow.png".into(), bytes: 8 }]);
        assert_eq!(coverage.attachment_limit_bytes, 5);
        assert_eq!(coverage.attachments, 0);
        let deploy = &imported.entries[0].children[0].children[1].id;
        assert!(list_attachments(&core, &grace, PageId { id: deploy.clone() }).unwrap().output.attachments.is_empty());
        let problem = imported.problems.iter().find(|problem| problem.file == "Deploy/flow.png").unwrap();
        assert_eq!(
            problem.message,
            "It is 8 bytes, larger than 5 bytes, the most this Turtle accepts for one file, so it was left out. Whoever runs Turtle can raise that limit with TURTLE_MAX_ATTACHMENT_MB."
        );
    }

    #[test]
    fn a_started_import_from_confluence_tells_the_report_on_the_space_and_what_it_created_and_links_earlier_imports_as_its_last_step() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Wiki");
        let ops = area(&core, &grace, "Ops");
        let to_deploy = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link></p>";
        let runbook = import_with(&core, &grace, &ops, operations(to_deploy), Some(CONFLUENCE)).entries[0].id.clone();
        import_with(&core, &grace, &ops, operations("<p>Nothing to link.</p>"), Some(CONFLUENCE));

        let started = start_import_confluence(&core, &grace, ToImportFromConfluence { area_id: area_id.clone(), parent_id: None, zip: ZipGiven::sent(knowledge_base()), confluence_url: None })
            .unwrap()
            .output;
        let progress =
            crate::ops::import::get_import_progress(&core, &grace, running::OfImport { import_id: started.import_id }).unwrap().output;

        assert_eq!(progress.stage, running::Stage::Done);
        assert_eq!(progress.coverage.unwrap().space, "Knowledge Base");
        // The last step looked through the two Pages of earlier imports, after writing the four of the space.
        assert_eq!((progress.done, progress.total), (2, 2));
        let imported = progress.imported.unwrap();
        assert_eq!(imported.entries[0].title, "Home");
        assert_eq!(outline(&core, &grace, &area_id), ["Home", "  Guides (folder)", "    Set up", "    Deploy", "  Contact", "Import report: Knowledge Base (2023-11-14)"]);
        let deploy = &imported.entries[0].children[0].children[1].id;
        assert_eq!(markdown_of(&core, &grace, &runbook), format!("[Deploy](turtle:{deploy})\n"));
    }

    #[test]
    fn only_someone_with_write_can_import_and_then_nothing_is_created() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area_id = area(&core, &grace, "Wiki");
        crate::ops::testing::give_role(&core, &area_id, &ken, crate::ops::permissions::Role::Read);

        let refused = import_confluence(&core, &ken, ToImportFromConfluence { area_id: area_id.clone(), parent_id: None, zip: ZipGiven::sent(knowledge_base()), confluence_url: None }).unwrap_err();

        assert_eq!(refused.kind(), "not_permitted");
        assert!(outline(&core, &grace, &area_id).is_empty());
    }

    #[test]
    fn a_zip_that_is_no_export_or_cannot_be_read_is_refused_with_what_to_do() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let message = |files: &[(&str, &[u8])]| {
            let content = zip_of(files);
            match check_confluence_import(&core, &grace, ConfluenceExport { zip: ZipGiven::sent(content), confluence_url: None }).unwrap_err() {
                OpError::InvalidInput(message) => message,
                other => panic!("{other:?}"),
            }
        };

        assert_eq!(
            message(&[("Runbook.md", b"# Hi")]),
            "This ZIP is not a Confluence space export. In Confluence, export the space as CSV or XML and choose that ZIP."
        );
        assert_eq!(
            message(&[("spaces.csv.gz", b"spaceid,spacename,spacekey\n1,KB,KB\n"), ("content.csv.gz", b"\x1f\x8b broken")]),
            "The export's content.csv could not be read. Export the space from Confluence again and choose the new ZIP."
        );
        assert_eq!(
            message(&[("entities.xml", b"<hibernate-generic><object class=\"Page\">")]),
            "The export's entities.xml could not be read. Export the space from Confluence again and choose the new ZIP."
        );
    }

    /// A space "Operations" (OPS) with one page, "Runbook", holding `storage`.
    fn operations(storage: &str) -> String {
        export(&[space("1", "OPS", "Operations"), page("90", "Runbook", None, None, Some("900")).xml(), body("900", "90", storage)], &[])
    }

    /// Links to "Deploy" of the space KB, by space key and title and by its page ID in a web address.
    const TO_DEPLOY: &str = "<p>See <ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link> and <a href=\"https://wiki.example/wiki/spaces/KB/pages/20/Deploy\">Deploy</a>.</p>";
    /// What those links read as when "Deploy" is no Page they can point at.
    const TO_NO_PAGE: &str = "See Deploy and [Deploy](<https://wiki.example/wiki/spaces/KB/pages/20/Deploy>).\n";

    fn import_with(core: &Core, by: &Principal, area_id: &str, content: String, confluence_url: Option<&str>) -> ImportedFromConfluence {
        let input = ToImportFromConfluence { area_id: area_id.into(), parent_id: None, zip: ZipGiven::sent(content), confluence_url: confluence_url.map(Into::into) };
        import_confluence(core, by, input).unwrap().output
    }

    /// The Page "Deploy" of an imported `knowledge_base`.
    fn deploy_of(imported: &ImportedFromConfluence) -> String {
        imported.entries[0].children[0].children[1].id.clone()
    }

    fn links_found(coverage: &Coverage) -> Vec<(&str, u32)> {
        coverage.elements.iter().filter(|found| found.name.starts_with("link")).map(|found| (found.name.as_str(), found.count)).collect()
    }

    #[test]
    fn a_link_into_a_space_imported_earlier_becomes_a_page_link_also_once_that_page_is_renamed_and_moved() {
        use crate::ops::moves::{move_entry, MoveEntry, Place};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let (wiki, ops) = (area(&core, &grace, "Wiki"), area(&core, &grace, "Ops"));
        let deploy = deploy_of(&import_with(&core, &grace, &wiki, knowledge_base(), None));
        crate::ops::tree::rename_page(&core, &grace, crate::ops::tree::RenameEntry { id: deploy.clone(), title: "Ship it".into() }).unwrap();
        move_entry(&core, &grace, MoveEntry { id: deploy.clone(), to: Place { area_id: ops.clone(), parent_id: None, before_id: None } }).unwrap();

        let checked = check_confluence_import(&core, &grace, ConfluenceExport { zip: ZipGiven::sent(operations(TO_DEPLOY)), confluence_url: None }).unwrap().output;
        let imported = import_with(&core, &grace, &ops, operations(TO_DEPLOY), None);

        assert_eq!(markdown_of(&core, &grace, &imported.entries[0].id), format!("See [Ship it](turtle:{deploy}) and [Ship it](turtle:{deploy}).\n"));
        assert_eq!(links_found(&imported.coverage), [("link to a page", 2)]);
        assert_eq!(links_found(&checked), links_found(&imported.coverage));
    }

    #[test]
    fn a_link_takes_the_page_of_the_latest_import_and_none_that_is_in_the_trash_undone_or_not_the_importers_to_read() {
        use crate::ops::import::record::{undo_import, ImportToUndo};
        use crate::ops::trash::{move_to_trash, restore_from_trash, EntryId};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let (wiki, ops) = (area(&core, &grace, "Wiki"), area(&core, &grace, "Ops"));
        crate::ops::testing::give_role(&core, &ops, &ken, crate::ops::permissions::Role::Write);
        let first = import_with(&core, &grace, &wiki, knowledge_base(), None);
        let second = import_with(&core, &grace, &wiki, knowledge_base(), None);
        let runbook = |by: &Principal| markdown_of(&core, by, &import_with(&core, by, &ops, operations(TO_DEPLOY), None).entries[0].id);
        let to = |deploy: &str| format!("See [Deploy](turtle:{deploy}) and [Deploy](turtle:{deploy}).\n");

        assert_eq!(runbook(&grace), to(&deploy_of(&second)));
        // Ken holds no Role on the Wiki, so to him neither Deploy is there.
        assert_eq!(runbook(&ken), TO_NO_PAGE);

        move_to_trash(&core, &grace, EntryId { id: deploy_of(&second) }).unwrap();
        assert_eq!(runbook(&grace), to(&deploy_of(&first)));

        undo_import(&core, &grace, ImportToUndo { import_id: first.import_id.clone() }).unwrap();
        assert_eq!(runbook(&grace), TO_NO_PAGE);
        // What an undone import created stays out, also once it is restored.
        restore_from_trash(&core, &grace, EntryId { id: first.entries[0].id.clone() }).unwrap();
        assert_eq!(runbook(&grace), TO_NO_PAGE);
    }

    #[test]
    fn a_link_to_a_page_that_was_not_imported_leads_to_it_in_confluence_when_the_importer_gave_its_address() {
        // One link names another space and a title that needs encoding; the
        // other names no space, as a link to an archived page of this one does.
        let storage = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Q&amp;A: R/3 + SAP? Über uns\" /></ac:link> \
            <ac:link><ri:page ri:content-title=\"Old plan\" /></ac:link></p>";
        let elsewhere = "https://example.atlassian.net/wiki/pages/viewpage.action?spaceKey=KB&title=Q%26A%3A+R%2F3+%2B+SAP%3F+%C3%9Cber+uns";
        let archived = "https://example.atlassian.net/wiki/pages/viewpage.action?spaceKey=OPS&title=Old+plan";
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ops = area(&core, &grace, "Ops");

        for confluence_url in ["https://example.atlassian.net/wiki", " https://example.atlassian.net/wiki/ "] {
            let input = ConfluenceExport { zip: ZipGiven::sent(operations(storage)), confluence_url: Some(confluence_url.into()) };
            let checked = check_confluence_import(&core, &grace, input).unwrap().output;
            let imported = import_with(&core, &grace, &ops, operations(storage), Some(confluence_url));

            let runbook = &imported.entries[0].id;
            // Markdown writes the `&` of an address with a backslash before it, and reads it back without.
            let markdown = markdown_of(&core, &grace, runbook);
            assert_eq!(
                markdown,
                "[Q\\&A: R/3 + SAP? Über uns](<https://example.atlassian.net/wiki/pages/viewpage.action?spaceKey=KB\\&title=Q%26A%3A+R%2F3+%2B+SAP%3F+%C3%9Cber+uns>) \
                 [Old plan](<https://example.atlassian.net/wiki/pages/viewpage.action?spaceKey=OPS\\&title=Old+plan>)\n"
            );
            let mut addresses = Vec::new();
            crate::ops::export::for_each_inline(&mut crate::markdown::from_markdown(&markdown), &mut |inline| {
                if let crate::model::Inline::Text { marks, .. } = inline {
                    addresses.extend(marks.link.clone());
                }
            });
            assert_eq!(addresses, [elsewhere, archived]);
            assert_eq!(links_found(&imported.coverage), [("link to a page outside the space", 2)]);
            assert_eq!(links_found(&checked), links_found(&imported.coverage));
            let report = markdown_of(&core, &grace, imported.report_page_id.as_deref().unwrap());
            assert!(report.contains(&format!("- [ ] [Runbook](turtle:{runbook}): Approximately: link to a page outside the space ×2.")), "{report}");
        }
    }

    #[test]
    fn without_the_address_of_confluence_a_link_to_a_page_that_was_not_imported_keeps_only_its_text() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ops = area(&core, &grace, "Ops");

        let imported = import_with(&core, &grace, &ops, operations(TO_DEPLOY), None);

        assert_eq!(markdown_of(&core, &grace, &imported.entries[0].id), TO_NO_PAGE);
        assert_eq!(links_found(&imported.coverage), [("link to a page outside the space", 1), ("link", 1)]);
    }

    const CONFLUENCE: &str = "https://example.atlassian.net/wiki";

    fn versions_of(core: &Core, reader: &Principal, page_id: &str) -> Vec<crate::ops::versions::VersionSummary> {
        crate::ops::versions::list_versions(core, reader, crate::ops::versions::VersionsOfPage { page_id: page_id.into() }).unwrap().output.versions
    }

    #[test]
    fn a_space_imported_later_turns_the_links_earlier_imports_kept_to_it_into_page_links_in_one_version_by_the_importer() {
        use crate::ops::permissions::Role;
        use crate::ops::versions::Author;
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let (ops, wiki) = (area(&core, &grace, "Ops"), area(&core, &grace, "Wiki"));
        crate::ops::testing::give_role(&core, &ops, &ken, Role::Write);
        crate::ops::testing::give_role(&core, &wiki, &ken, Role::Write);
        // Two links to Deploy, so the Page shows that one Version holds both.
        let twice = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link> and <ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link></p>";
        let runbook = import_with(&core, &grace, &ops, operations(twice), Some(CONFLUENCE)).entries[0].id.clone();
        let quiet = import_with(&core, &grace, &ops, operations("<p>Nothing to link.</p>"), Some(CONFLUENCE)).entries[0].id.clone();
        let (runbook_versions, quiet_versions) = (versions_of(&core, &grace, &runbook).len(), versions_of(&core, &grace, &quiet).len());

        let imported = import_with(&core, &ken, &wiki, knowledge_base(), None);

        let deploy = deploy_of(&imported);
        assert_eq!(markdown_of(&core, &grace, &runbook), format!("[Deploy](turtle:{deploy}) and [Deploy](turtle:{deploy})\n"));
        let versions = versions_of(&core, &grace, &runbook);
        assert_eq!(versions.len(), runbook_versions + 1);
        assert!(matches!(&versions[0].authors[..], [Author::Member { name, .. }] if name == "Ken"), "{:?}", versions[0].authors);
        assert_eq!(versions_of(&core, &grace, &quiet).len(), quiet_versions);
        let before = crate::ops::versions::get_version(&core, &grace, crate::ops::versions::VersionOfPage { page_id: runbook.clone(), number: versions[1].number }).unwrap().output;
        let to_confluence = "[Deploy](<https://example.atlassian.net/wiki/pages/viewpage.action?spaceKey=KB\\&title=Deploy>)";
        assert_eq!(before.markdown, format!("{to_confluence} and {to_confluence}\n"));
        assert_eq!(imported.earlier_links, LinkedEarlier { links: 2, pages: 1, skipped: 0 });
    }

    /// A space "Knowledge Base" (KB) with the one page titled `title`.
    fn knowledge_base_holding(title: &str) -> String {
        export(&[space("1", "KB", "Knowledge Base"), page("2", "PLACEHOLDER", None, None, Some("200")).xml().replace("PLACEHOLDER", title), body("200", "2", "<p>Here.</p>")], &[])
    }

    #[test]
    fn a_title_that_needs_encoding_is_matched_whatever_address_confluence_was_given_as() {
        let title = "Q&A: R/3 + SAP? Über uns";
        let encoded = "Q%26A%3A+R%2F3+%2B+SAP%3F+%C3%9Cber+uns";
        // One link kept with the address given to this import, one written in Confluence with another host and scheme.
        let storage = format!(
            "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Q&amp;A: R/3 + SAP? Über uns\" /></ac:link> \
             <a href=\"http://old-confluence.example.com/pages/viewpage.action?spaceKey=KB&amp;title={encoded}\">old</a></p>"
        );
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let (ops, wiki) = (area(&core, &grace, "Ops"), area(&core, &grace, "Wiki"));
        let runbook = import_with(&core, &grace, &ops, operations(&storage), Some(CONFLUENCE)).entries[0].id.clone();

        let imported = import_with(&core, &grace, &wiki, knowledge_base_holding(title), None);

        let target = &imported.entries[0].id;
        assert_eq!(markdown_of(&core, &grace, &runbook), format!("[Q\\&A: R/3 + SAP? Über uns](turtle:{target}) [Q\\&A: R/3 + SAP? Über uns](turtle:{target})\n"));
        assert_eq!(imported.earlier_links, LinkedEarlier { links: 2, pages: 1, skipped: 0 });
    }

    #[test]
    fn a_link_in_a_page_no_confluence_import_created_or_naming_no_page_of_the_import_is_left_alone() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let (ops, wiki) = (area(&core, &grace, "Ops"), area(&core, &grace, "Wiki"));
        let to_deploy = "[Deploy](<https://example.atlassian.net/wiki/pages/viewpage.action?spaceKey=KB&title=Deploy>)";
        let written = crate::ops::tree::create_page(
            &core,
            &grace,
            crate::ops::tree::NewPage::with_markdown(crate::ops::tree::NewEntry { area_id: ops.clone(), parent_id: None, title: "Notes".into() }, Some(to_deploy.into())),
        )
        .unwrap()
        .output
        .id;
        let elsewhere = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Nowhere\" /></ac:link> \
            <ac:link><ri:page ri:space-key=\"HR\" ri:content-title=\"Deploy\" /></ac:link></p>";
        let runbook = import_with(&core, &grace, &ops, operations(elsewhere), Some(CONFLUENCE)).entries[0].id.clone();
        let (written_before, runbook_before) = (markdown_of(&core, &grace, &written), markdown_of(&core, &grace, &runbook));
        let versions_before = versions_of(&core, &grace, &runbook).len();

        let imported = import_with(&core, &grace, &wiki, knowledge_base(), None);

        assert_eq!(markdown_of(&core, &grace, &written), written_before);
        assert_eq!(markdown_of(&core, &grace, &runbook), runbook_before);
        assert_eq!(versions_of(&core, &grace, &runbook).len(), versions_before);
        assert_eq!(imported.earlier_links, LinkedEarlier::default());
        let report = markdown_of(&core, &grace, imported.report_page_id.as_deref().unwrap());
        assert!(!report.contains("Links from earlier imports"), "{report}");
    }

    #[test]
    fn a_page_the_importer_may_not_change_keeps_its_links_to_confluence_and_is_counted_in_the_report_without_its_name() {
        use crate::ops::permissions::Role;
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let (ops, hr, wiki) = (area(&core, &grace, "Ops"), area(&core, &grace, "HR"), area(&core, &grace, "Wiki"));
        crate::ops::testing::give_role(&core, &wiki, &ken, Role::Write);
        // Ken may read the Runbook in HR but not change it, and may not read the one in Ops.
        crate::ops::testing::give_role(&core, &hr, &ken, Role::Read);
        let to_deploy = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link></p>";
        let hidden = import_with(&core, &grace, &ops, operations(to_deploy), Some(CONFLUENCE)).entries[0].id.clone();
        let readable = import_with(&core, &grace, &hr, operations(to_deploy), Some(CONFLUENCE)).entries[0].id.clone();
        let kept = "[Deploy](<https://example.atlassian.net/wiki/pages/viewpage.action?spaceKey=KB\\&title=Deploy>)\n";

        let imported = import_with(&core, &ken, &wiki, knowledge_base(), None);

        assert_eq!(markdown_of(&core, &grace, &hidden), kept);
        assert_eq!(markdown_of(&core, &grace, &readable), kept);
        assert_eq!(imported.earlier_links, LinkedEarlier { links: 0, pages: 0, skipped: 2 });
        let report = markdown_of(&core, &ken, imported.report_page_id.as_deref().unwrap());
        let section: Vec<&str> = report.lines().skip_while(|line| *line != "## Links from earlier imports").skip(2).take_while(|line| !line.is_empty()).collect();
        assert_eq!(section, ["- 2 Pages imported from Confluence before hold links to this space that still lead to Confluence: whoever imported this space may not change them."]);
        assert!(!report.contains(&hidden) && !report.contains(&readable), "{report}");
    }

    #[test]
    fn the_progress_of_linking_counts_only_the_pages_the_importer_may_read() {
        use crate::ops::permissions::Role;
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let (ops, hr) = (area(&core, &grace, "Ops"), area(&core, &grace, "HR"));
        crate::ops::testing::give_role(&core, &hr, &ken, Role::Read);
        let to_deploy = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link></p>";
        import_with(&core, &grace, &ops, operations(to_deploy), Some(CONFLUENCE));
        import_with(&core, &grace, &hr, operations(to_deploy), Some(CONFLUENCE));

        let steps = std::cell::RefCell::new(Vec::new());
        let progress = |step: super::super::Step| {
            if let super::super::Step::Linking { done, total } = step {
                steps.borrow_mut().push((done, total));
            }
        };
        let imported = HashMap::from([("Deploy".to_string(), "deploy".to_string())]);
        let linked = linking::link_earlier(&core, &ken, "later", "KB", &imported, &progress, &mut Vec::new());

        assert_eq!(steps.into_inner(), [(0, 1), (1, 1)]);
        assert_eq!(linked.skipped, 2);
    }

    #[test]
    fn the_report_tells_how_many_links_in_how_many_pages_were_turned_into_page_links() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let (ops, wiki) = (area(&core, &grace, "Ops"), area(&core, &grace, "Wiki"));
        let to_both = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link> <ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Set up\" /></ac:link></p>";
        let to_deploy = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link></p>";
        import_with(&core, &grace, &ops, operations(to_both), Some(CONFLUENCE));
        import_with(&core, &grace, &ops, operations(to_deploy), Some(CONFLUENCE));

        let imported = import_with(&core, &grace, &wiki, knowledge_base(), None);

        assert_eq!(imported.earlier_links, LinkedEarlier { links: 3, pages: 2, skipped: 0 });
        let report = markdown_of(&core, &grace, imported.report_page_id.as_deref().unwrap());
        assert!(
            report.contains("## Links from earlier imports\n\n- 3 links in 2 Pages imported from Confluence before led to this space in Confluence and now lead to its Pages here.\n"),
            "{report}"
        );
    }

    #[test]
    fn a_page_in_the_trash_is_left_alone_and_not_counted() {
        use crate::ops::trash::{move_to_trash, restore_from_trash, EntryId};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let (ops, wiki) = (area(&core, &grace, "Ops"), area(&core, &grace, "Wiki"));
        let to_deploy = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link></p>";
        let runbook = import_with(&core, &grace, &ops, operations(to_deploy), Some(CONFLUENCE)).entries[0].id.clone();
        move_to_trash(&core, &grace, EntryId { id: runbook.clone() }).unwrap();

        let imported = import_with(&core, &grace, &wiki, knowledge_base(), None);

        assert_eq!(imported.earlier_links, LinkedEarlier::default());
        restore_from_trash(&core, &grace, EntryId { id: runbook.clone() }).unwrap();
        assert_eq!(markdown_of(&core, &grace, &runbook), "[Deploy](<https://example.atlassian.net/wiki/pages/viewpage.action?spaceKey=KB\\&title=Deploy>)\n");
    }

    #[test]
    fn undoing_the_later_import_leaves_the_page_links_which_work_again_once_their_target_is_restored() {
        use crate::ops::import::record::{undo_import, ImportToUndo};
        use crate::ops::trash::{restore_from_trash, EntryId};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let (ops, wiki) = (area(&core, &grace, "Ops"), area(&core, &grace, "Wiki"));
        let to_deploy = "<p><ac:link><ri:page ri:space-key=\"KB\" ri:content-title=\"Deploy\" /></ac:link></p>";
        let runbook = import_with(&core, &grace, &ops, operations(to_deploy), Some(CONFLUENCE)).entries[0].id.clone();
        let imported = import_with(&core, &grace, &wiki, knowledge_base(), None);
        let deploy = deploy_of(&imported);

        undo_import(&core, &grace, ImportToUndo { import_id: imported.import_id.clone() }).unwrap();

        // A Page link to a Page in the Trash shows no title.
        assert_eq!(markdown_of(&core, &grace, &runbook), format!("[No access](turtle:{deploy})\n"));
        restore_from_trash(&core, &grace, EntryId { id: imported.entries[0].id.clone() }).unwrap();
        assert_eq!(markdown_of(&core, &grace, &runbook), format!("[Deploy](turtle:{deploy})\n"));
    }

    #[test]
    fn an_address_of_confluence_that_is_no_web_address_is_refused_before_anything_is_read_or_created() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ops = area(&core, &grace, "Ops");
        let zip = base64::engine::general_purpose::STANDARD.decode(operations(TO_DEPLOY)).unwrap();
        let upload_id = crate::ops::import::uploads::uploaded(&core, &grace, &zip);
        let importing = |confluence_url: &str| ToImportFromConfluence {
            area_id: ops.clone(),
            parent_id: None,
            zip: ZipGiven::uploaded(&upload_id),
            confluence_url: Some(confluence_url.into()),
        };

        for not_one in ["example.atlassian.net/wiki", "ftp://example.org/wiki", "javascript:alert(1)", "https://", "https://example.org/wiki?x=1", "https://exa mple.org"] {
            let refused = import_confluence(&core, &grace, importing(not_one)).unwrap_err();
            assert_eq!(
                (refused.kind(), refused.message()),
                ("invalid_input", "Give the address of your Confluence as its web address, such as https://example.atlassian.net/wiki, or leave it out."),
                "{not_one}"
            );
            assert_eq!(start_import_confluence(&core, &grace, importing(not_one)).unwrap_err().kind(), "invalid_input");
            let checking = ConfluenceExport { zip: ZipGiven::uploaded(&upload_id), confluence_url: Some(not_one.into()) };
            assert_eq!(check_confluence_import(&core, &grace, checking).unwrap_err().kind(), "invalid_input");
        }
        assert!(outline(&core, &grace, &ops).is_empty());

        // The upload was not used up by an import that was refused.
        import_confluence(&core, &grace, importing("http://confluence.example.com")).unwrap();
        assert_eq!(outline(&core, &grace, &ops)[0], "Runbook");
    }
}
