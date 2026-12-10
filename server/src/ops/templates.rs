//! Templates: Pages that are starting points for new Pages. A Template stays
//! an ordinary Page, written, versioned, moved and trashed like any other and
//! read only by whoever may read it; it is marked as one for the Area it is
//! in, or for the whole Workspace. A Page made from it is a copy of its
//! content, Attachments and Tags, and owes it nothing afterwards. The mark is
//! no part of the content, so whoever has the Page open is told of a change
//! to it the way they are told of its Tags.

use super::areas::{self, Area};
use super::attachments;
use super::export::{attachment_id, for_each_inline};
use super::permissions::{self, Role};
use super::tree::{self, Entry, Kind, NewEntry, Page, PageId};
use super::{Catalogue, Core, OpError, OpResult, Principal};
use super::accounts::InterfaceLanguage;
use crate::live::Author;
use crate::model::{placeholder, Fill, Inline, Marks};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue
        .add(
            "list_templates",
            "Lists the Templates a Page created in an Area can start from, as create_page takes them: the Area's own and those of the whole Workspace, only those the caller can read, and none in the Trash. The Area's come first, each group by title.",
            list_templates,
        )
        .changes = false;
    catalogue.add(
        "set_template",
        "Makes a Page a Template, a starting point for new Pages, for its own Area or for the whole Workspace, or stops it being one; returns the Page. It stays an ordinary Page in every other way. Needs the Write Role on the Page; only a Workspace Admin makes a Template for the whole Workspace or changes one, and a Page in a Personal Area is a Template for that Area only.",
        set_template,
    );
    catalogue.add(
        "set_default_template",
        "Chooses the Template a new Page of an Area starts from in the web app, unless whoever creates it picks an empty Page or another Template, or chooses none again; returns the Area, whose `default_template_id` tells it. It is one of the Templates list_templates offers for the Area: one of the Area or one of the whole Workspace. create_page is not changed by it: it starts from a Template only when given one. Needs the Admin Role on the Area; a Member chooses it for their Personal Area too.",
        set_default_template,
    );
}

/// What a Template is for: the Area it is in, or every Area of the Workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateFor {
    /// The Area it is in now, wherever it is moved.
    Area,
    /// Every Area of the Workspace.
    Workspace,
}

impl TemplateFor {
    pub(super) fn stored(self) -> &'static str {
        match self {
            TemplateFor::Area => "area",
            TemplateFor::Workspace => "workspace",
        }
    }

    pub(super) fn from_stored(stored: &str) -> Option<TemplateFor> {
        match stored {
            "area" => Some(TemplateFor::Area),
            "workspace" => Some(TemplateFor::Workspace),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TemplatesOfArea {
    /// The Area a Page would be created in.
    pub area_id: String,
}

/// The Templates a Page created in an Area can start from.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Templates {
    /// The Area's own first, then those of the whole Workspace, each group
    /// by title.
    pub templates: Vec<OfferedTemplate>,
}

/// A Template a new Page can start from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OfferedTemplate {
    /// The Template's ID, which create_page takes as `template_id`.
    pub id: String,
    pub title: String,
    /// Whether it is the Area's own or one of the whole Workspace.
    pub template: TemplateFor,
    /// The Area the Template is in.
    pub area_id: String,
    pub area_name: String,
    /// Whether it is the one a new Page of the Area asked for starts from in
    /// the web app, as its Admin chose with set_default_template. At most
    /// one is.
    pub is_default: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TemplateMark {
    pub page_id: String,
    /// What the Page is a Template for; absent or null to stop it being one.
    #[serde(default)]
    pub template: Option<TemplateFor>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DefaultTemplate {
    pub area_id: String,
    /// The ID of a Template list_templates offers for the Area; absent or
    /// null for new Pages to start empty.
    #[serde(default)]
    pub template_id: Option<String>,
}

const NO_SUCH_TEMPLATE: &str = "There is no such Template.";

pub fn list_templates(core: &Core, principal: &Principal, input: TemplatesOfArea) -> OpResult<Templates> {
    areas::signed_in(principal)?;
    let db = core.db();
    let area = areas::readable_area(&db, principal, &input.area_id)?;
    let mut statement = db.prepare(
        "SELECT nodes.id, nodes.title, nodes.template, nodes.area_id, areas.name
         FROM nodes JOIN areas ON areas.id = nodes.area_id
         WHERE nodes.kind = 'page'
           AND ((nodes.template = 'area' AND nodes.area_id = ?1) OR nodes.template = 'workspace')",
    )?;
    let rows = statement.query_map([&area.id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?, row.get::<_, String>(4)?))
    })?;
    let default = default_in(&db, principal, &area.id)?;
    let mut templates = Vec::new();
    for row in rows {
        let (id, title, template, area_id, area_name) = row?;
        let Some(template) = TemplateFor::from_stored(&template) else { continue };
        // Hidden is not found, and the Trash is out of reach: role_on decides both.
        if permissions::role_on(&db, principal, &id)?.is_some() {
            let is_default = default.as_ref() == Some(&id);
            templates.push(OfferedTemplate { id, title, template, area_id, area_name, is_default });
        }
    }
    templates.sort_by(|a, b| {
        (a.template != TemplateFor::Area, a.title.to_lowercase(), &a.id).cmp(&(b.template != TemplateFor::Area, b.title.to_lowercase(), &b.id))
    });
    Ok(Templates { templates }.into())
}

pub fn set_template(core: &Core, principal: &Principal, input: TemplateMark) -> OpResult<Page> {
    areas::signed_in(principal)?;
    {
        let db = core.db();
        let found = tree::readable_entry(&db, principal, &input.page_id, Some(Kind::Page))?;
        if found.role < Role::Write {
            return Err(OpError::NotPermitted(
                "Only someone with the Write Role can make this Page a Template or stop it being one.".into(),
            ));
        }
        let was = template_of(&db, &input.page_id)?;
        if was != input.template && (was == Some(TemplateFor::Workspace) || input.template == Some(TemplateFor::Workspace)) {
            super::require_workspace_admin(
                principal,
                "Only a Workspace Admin can make a Template for the whole Workspace or change one.",
            )?;
            if areas::readable_area(&db, principal, &found.area_id)?.personal {
                return Err(OpError::NotPermitted(
                    "A Page in a Personal Area can be a Template for that Area only.".into(),
                ));
            }
        }
        db.execute(
            "UPDATE nodes SET template = ?1 WHERE id = ?2",
            rusqlite::params![input.template.map(TemplateFor::stored), input.page_id],
        )?;
        // Told while the database is held, so two changes reach an open Page
        // in the order they were made.
        core.live().template_changed(&input.page_id, &input.template);
    }
    core.page_changed(&input.page_id);
    tree::get_page(core, principal, PageId { id: input.page_id })
}

pub fn set_default_template(core: &Core, principal: &Principal, input: DefaultTemplate) -> OpResult<Area> {
    areas::signed_in(principal)?;
    let db = core.db();
    // Access is checked before the input, so an unreadable Area stays hidden
    // whatever Template is sent.
    let area = areas::readable_area(&db, principal, &input.area_id)?;
    if area.role < Role::Admin {
        return Err(OpError::NotPermitted(
            "Only an Admin of this Area can choose the Template its new Pages start from.".into(),
        ));
    }
    if let Some(template_id) = &input.template_id {
        offered(&db, principal, &area.id, template_id)?;
    }
    db.execute(
        "UPDATE areas SET default_template_id = ?1 WHERE id = ?2",
        rusqlite::params![input.template_id, area.id],
    )?;
    Ok(Area { default_template_id: input.template_id, ..area }.into())
}

/// The Template a new Page of the Area starts from for this principal: the
/// one its Admin chose, while it is a Template offered to them there. Chosen
/// once, it stops holding without an error when it is unmarked, moved to
/// another Area, put in the Trash or hidden from them, and holds again when
/// that is undone.
pub(super) fn default_in(db: &Connection, principal: &Principal, area_id: &str) -> Result<Option<String>, OpError> {
    let chosen: Option<Option<String>> =
        db.query_row("SELECT default_template_id FROM areas WHERE id = ?1", [area_id], |row| row.get(0)).optional()?;
    let Some(template_id) = chosen.flatten() else { return Ok(None) };
    match offered(db, principal, area_id, &template_id) {
        Ok(()) => Ok(Some(template_id)),
        Err(OpError::NotFound(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether a Page is a Template, and for what. Does not check who may read it.
pub fn template_of(db: &Connection, page_id: &str) -> rusqlite::Result<Option<TemplateFor>> {
    let stored: Option<Option<String>> =
        db.query_row("SELECT template FROM nodes WHERE id = ?1", [page_id], |row| row.get(0)).optional()?;
    Ok(stored.flatten().as_deref().and_then(TemplateFor::from_stored))
}

/// A Template the principal may start a Page from in the Area: one of that
/// Area or of the whole Workspace, which they can read. Any other answers
/// like one that does not exist.
fn offered(db: &Connection, principal: &Principal, area_id: &str, template_id: &str) -> Result<(), OpError> {
    let not_found = || OpError::NotFound(NO_SUCH_TEMPLATE.into());
    let found: Option<(String, String)> = db
        .query_row(
            "SELECT area_id, template FROM nodes WHERE id = ?1 AND kind = 'page' AND template IS NOT NULL",
            [template_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (template_area, template) = found.ok_or_else(not_found)?;
    let for_this_area = template == TemplateFor::Workspace.stored() || template_area == area_id;
    if !for_this_area || permissions::role_on(db, principal, template_id)?.is_none() {
        return Err(not_found());
    }
    Ok(())
}

/// Creates a Page from a Template: its content as the first Version, by the
/// principal, with its placeholders filled in, with copies of its
/// Attachments, and its Tags. The Page is there with all of that, or not at
/// all.
pub(super) fn create_from_template(core: &Core, principal: &Principal, entry: NewEntry, template_id: &str) -> OpResult<Entry> {
    areas::signed_in(principal)?;
    {
        let db = core.db();
        // Where the Page goes is checked first, as for any other Page.
        let (area, _) = tree::writable_parent(&db, principal, &entry.area_id, entry.parent_id.as_deref())?;
        offered(&db, principal, &area.id, template_id)?;
        // Checked before anything is created, so a refusal leaves nothing behind.
        if let Some(name) = attachments::larger_than_limit(core, &db, template_id)? {
            let size = attachments::size_in_words(core.attachment_limit());
            return Err(OpError::InvalidInput(format!(
                "The Attachment {name} of this Template is larger than {size}, the most this Turtle accepts, so no Page was created from it. Remove it from the Template, or ask whoever runs Turtle to raise the limit."
            )));
        }
    }
    let mut content = core.live().content(template_id)?;
    // Filled in before the Page is made, so a failure leaves nothing behind.
    fill_placeholders(core, principal, &mut content)?;
    Ok(store_copy(core, principal, entry, template_id, content, None)?.into())
}

/// Stores a new Page made from `source`: `content`, the source's as the
/// caller made it, as its first Version by the principal, copies of the
/// source's Attachments, which the content is pointed at, and its Tags. It
/// goes last beneath its parent, or right after `after`. The Page is there
/// with all of that, or not at all.
pub(super) fn store_copy(
    core: &Core,
    principal: &Principal,
    entry: NewEntry,
    source: &str,
    mut content: Vec<crate::model::Block>,
    after: Option<&str>,
) -> Result<Entry, OpError> {
    let author = super::tokens::author_of(core, principal)?;
    let now = core.now();
    let created = {
        let mut db = core.db();
        // The Page and all the source gives it are one step: when any of it
        // fails, the transaction is dropped and nothing of the Page is left.
        // The Attachment files need no undoing, for a copy holds the file the
        // source's Attachment holds. It takes the write lock before it reads:
        // a deferred one that reads first fails at its first write when the
        // open Pages' connection has saved in between.
        let transaction = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let created = tree::insert_page(&transaction, principal, entry, now)?;
        if let Some(after) = after {
            super::moves::put_after(&transaction, &created.id, after)?;
        }
        let copies = attachments::copy_all(&transaction, source, &created.id, now)?;
        point_at_copies(&mut content, &copies);
        transaction.execute(
            "INSERT INTO page_tags (page_id, tag) SELECT ?1, tag FROM page_tags WHERE page_id = ?2",
            [created.id.as_str(), source],
        )?;
        if !content.is_empty() {
            crate::live::Pages::store_new(&transaction, &created.id, &content, &author, now)?;
        }
        transaction.commit()?;
        created
    };
    core.page_changed(&created.id);
    Ok(created)
}

/// Turns each placeholder of a Template's content into the plain text it
/// stands for, as a Page is made from it: today's date, written out in the
/// creator's language, and the creator's name. One whose `fill` this Turtle
/// does not know stays a placeholder.
fn fill_placeholders(core: &Core, principal: &Principal, content: &mut [crate::model::Block]) -> Result<(), OpError> {
    // Most Templates hold none, and then nobody's name or language is looked up.
    let mut fills = Vec::new();
    for_each_inline(content, &mut |inline| {
        if let Inline::UnknownDirective { source } = inline {
            fills.extend(placeholder(source).and_then(|placeholder| placeholder.fill));
        }
    });
    if fills.is_empty() {
        return Ok(());
    }
    let date = if fills.contains(&Fill::Date) { today_in_words(core, principal)? } else { String::new() };
    let creator = if fills.contains(&Fill::Creator) { creator_name(core, principal)? } else { String::new() };
    for_each_inline(content, &mut |inline| {
        let Inline::UnknownDirective { source } = inline else { return };
        let text = match placeholder(source).and_then(|placeholder| placeholder.fill) {
            Some(Fill::Date) => date.clone(),
            Some(Fill::Creator) => creator.clone(),
            None => return,
        };
        *inline = Inline::Text { text, marks: Marks::default() };
    });
    Ok(())
}

/// Today's date written out in the language of whoever makes the Page: the
/// one the Member chose for the web app, also when an Agent acts for them;
/// English for a Member who follows their browser, which an operation does
/// not see, and for a standalone Agent. The day is the one in UTC.
fn today_in_words(core: &Core, principal: &Principal) -> Result<String, OpError> {
    let chosen = match principal {
        Principal::Member { id, .. } => super::accounts::chosen_language(&core.db(), id)?,
        _ => None,
    };
    let language = match chosen {
        Some(InterfaceLanguage::De) => crate::pdf::Language::German,
        Some(InterfaceLanguage::En) | None => crate::pdf::Language::English,
    };
    Ok(language.date(crate::pdf::Date::of(core.now())))
}

/// The name of whoever makes the Page, as plain text: a Member's name, and
/// for an Agent the name its changes are shown under, which is its Token's
/// when it acts for a Member.
fn creator_name(core: &Core, principal: &Principal) -> Result<String, OpError> {
    let (table, id) = match super::tokens::author_of(core, principal)? {
        Author::AgentForMember { agent, .. } => return Ok(agent),
        Author::Member(id) => ("members", id),
        Author::Agent(id) => ("agents", id),
    };
    Ok(core.db().query_row(&format!("SELECT name FROM {table} WHERE id = ?1"), [id], |row| row.get(0))?)
}

/// Points what shows or links to the Template's Attachments at their copies.
/// An address of another Page's Attachment stays as it is.
fn point_at_copies(content: &mut [crate::model::Block], copies: &HashMap<String, String>) {
    let repoint = |address: &mut String| {
        if let Some(copy) = attachment_id(address).and_then(|id| copies.get(id)) {
            *address = format!("/api/attachments/{copy}");
        }
    };
    for_each_inline(content, &mut |inline| match inline {
        Inline::Image { src, .. } => repoint(src),
        Inline::Text { marks: Marks { link: Some(href), .. }, .. } => repoint(href),
        _ => {}
    });
}

/// Turns the Workspace-wide Templates among these nodes into Templates of
/// their Area, for they were moved into a Personal Area, whose Pages are its
/// Member's alone. Gives the Pages it changed, so whoever has one of them open
/// is told once the move is committed.
pub(super) fn keep_to_personal_area<'a>(db: &Connection, nodes: impl IntoIterator<Item = &'a String>) -> rusqlite::Result<Vec<String>> {
    let mut statement = db.prepare("UPDATE nodes SET template = 'area' WHERE id = ?1 AND template = 'workspace'")?;
    let mut changed = Vec::new();
    for node in nodes {
        if statement.execute([node])? > 0 {
            changed.push(node.clone());
        }
    }
    Ok(changed)
}

/// Tells whoever has one of these Pages open that it is a Template of its
/// Area now, after `keep_to_personal_area` made it one.
pub(super) fn kept_to_personal_area(core: &Core, pages: &[String]) {
    for page in pages {
        core.live().template_changed(page, &Some(TemplateFor::Area));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::attachments::{attach_file, open_attachment, NewAttachment};
    use crate::ops::content::{get_page_markdown, OfPage};
    use crate::ops::tags::{add_tag, PageTag};
    use crate::ops::testing::{fresh, give_role, member, personal_area, TestCore};
    use crate::ops::tree::{create_page, get_tree, NewPage, TreeOfArea};
    use crate::ops::versions::{list_versions, Author, VersionsOfPage};
    use crate::ops::{catalogue, TokenLimits};
    use base64::Engine;
    use serde_json::json;

    /// Ada, a Workspace Admin, with the Area Engineering, where Ken may write
    /// and Dennis may read, and the Area Sales, which only Ada reaches.
    struct Setup {
        core: TestCore,
        ada: Principal,
        ken: Principal,
        dennis: Principal,
        engineering: String,
        sales: String,
    }

    fn setup() -> Setup {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let dennis = member(&core, "Dennis", false);
        let engineering = create_area(&core, &ada, NewArea { name: "Engineering".into() }).unwrap().output.id;
        let sales = create_area(&core, &ada, NewArea { name: "Sales".into() }).unwrap().output.id;
        give_role(&core, &engineering, &ken, Role::Write);
        give_role(&core, &engineering, &dennis, Role::Read);
        Setup { core, ada, ken, dennis, engineering, sales }
    }

    fn at_top(area_id: &str, title: &str) -> NewEntry {
        NewEntry { area_id: area_id.into(), parent_id: None, title: title.into() }
    }

    fn page(core: &Core, by: &Principal, area_id: &str, title: &str, markdown: &str) -> String {
        create_page(core, by, NewPage::with_markdown(at_top(area_id, title), Some(markdown.into()))).unwrap().output.id
    }

    fn mark(core: &Core, by: &Principal, page_id: &str, template: Option<TemplateFor>) -> Result<Page, OpError> {
        set_template(core, by, TemplateMark { page_id: page_id.into(), template }).map(|reply| reply.output)
    }

    fn from_template(core: &Core, by: &Principal, area_id: &str, title: &str, template_id: &str) -> Result<Entry, OpError> {
        let input = NewPage { entry: at_top(area_id, title), markdown: None, template_id: Some(template_id.into()) };
        create_page(core, by, input).map(|reply| reply.output)
    }

    /// The titles of the Templates offered in an Area, each with what it is for.
    fn offered_titles(core: &Core, to: &Principal, area_id: &str) -> Vec<(String, TemplateFor)> {
        let listed = list_templates(core, to, TemplatesOfArea { area_id: area_id.into() }).unwrap().output;
        listed.templates.into_iter().map(|template| (template.title, template.template)).collect()
    }

    fn markdown_of(core: &Core, reader: &Principal, page_id: &str) -> String {
        get_page_markdown(core, reader, OfPage { page_id: page_id.into() }).unwrap().output.markdown
    }

    const MEETING: &str = "# Meeting\n\nState: :status[DRAFT]{color=yellow}\n\n| Who | What |\n| --- | --- |\n| Ada | Minutes |\n\n- [ ] Send the minutes\n- [x] Book a room\n";

    #[test]
    fn a_page_made_from_a_template_has_its_content_and_tags_and_one_version_by_whoever_made_it() {
        let s = setup();
        let template = page(&s.core, &s.ada, &s.engineering, "Meeting notes", MEETING);
        add_tag(&s.core, &s.ada, PageTag { page_id: template.clone(), tag: "Meetings".into() }).unwrap();
        add_tag(&s.core, &s.ada, PageTag { page_id: template.clone(), tag: "minutes".into() }).unwrap();
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();

        let made = from_template(&s.core, &s.ken, &s.engineering, "Weekly 3 December", &template).unwrap();

        assert_eq!((made.title.as_str(), made.kind, made.template), ("Weekly 3 December", Kind::Page, None));
        assert_eq!(markdown_of(&s.core, &s.ken, &made.id), MEETING);
        let opened = tree::get_page(&s.core, &s.ken, PageId { id: made.id.clone() }).unwrap().output;
        assert_eq!(opened.tags, ["meetings", "minutes"]);
        assert_eq!(opened.template, None, "the new Page is no Template");
        let versions = list_versions(&s.core, &s.ken, VersionsOfPage { page_id: made.id.clone() }).unwrap().output.versions;
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].authors, [Author::Member { id: "member-ken".into(), name: "Ken".into() }]);
    }

    #[test]
    fn changing_the_template_later_changes_no_page_made_from_it() {
        let s = setup();
        let template = page(&s.core, &s.ada, &s.engineering, "Checklist", "- [ ] One\n");
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();
        let made = from_template(&s.core, &s.ken, &s.engineering, "Release", &template).unwrap();

        crate::ops::content::replace_page(&s.core, &s.ada, crate::ops::content::NewContent { page_id: template.clone(), markdown: "- [ ] Two\n".into() }).unwrap();
        add_tag(&s.core, &s.ada, PageTag { page_id: template, tag: "later".into() }).unwrap();

        assert_eq!(markdown_of(&s.core, &s.ken, &made.id), "- [ ] One\n");
        assert!(tree::get_page(&s.core, &s.ken, PageId { id: made.id }).unwrap().output.tags.is_empty());
    }

    fn attach(core: &Core, by: &Principal, page_id: &str, name: &str, content: &[u8]) -> String {
        let content = base64::engine::general_purpose::STANDARD.encode(content);
        attach_file(core, by, NewAttachment { page_id: page_id.into(), name: name.into(), content }).unwrap().output.id
    }

    /// The IDs of the Attachments the content shows or links to, in order.
    fn attachment_ids_in(markdown: &str) -> Vec<String> {
        markdown.split("/api/attachments/").skip(1).map(|rest| rest.chars().take_while(char::is_ascii_hexdigit).collect()).collect()
    }

    #[test]
    fn the_templates_images_and_files_show_in_the_new_page_for_its_readers_also_once_the_template_is_gone() {
        let s = setup();
        // A Template of the whole Workspace in an Area Dennis cannot read.
        let handbook = create_area(&s.core, &s.ada, NewArea { name: "Handbook".into() }).unwrap().output.id;
        give_role(&s.core, &handbook, &s.ken, Role::Read);
        let template = page(&s.core, &s.ada, &handbook, "Incident", "");
        let diagram = attach(&s.core, &s.ada, &template, "diagram.png", b"a diagram");
        let log = attach(&s.core, &s.ada, &template, "log.txt", b"a log");
        let markdown = format!("![Flow](/api/attachments/{diagram})\n\nSee [the log](/api/attachments/{log}).\n");
        crate::ops::content::replace_page(&s.core, &s.ada, crate::ops::content::NewContent { page_id: template.clone(), markdown }).unwrap();
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Workspace)).unwrap();

        let made = from_template(&s.core, &s.ken, &s.engineering, "Outage", &template).unwrap();

        let shown = attachment_ids_in(&markdown_of(&s.core, &s.dennis, &made.id));
        assert_eq!(shown.len(), 2);
        assert!(!shown.contains(&diagram) && !shown.contains(&log), "{shown:?} are copies");
        let read = |id: &str| open_attachment(&s.core, &s.dennis, id).map(|(attachment, content)| (attachment.name, attachment.page_id, content));
        let expected = [("diagram.png", b"a diagram".as_slice()), ("log.txt", b"a log".as_slice())];
        for (id, (name, content)) in shown.iter().zip(expected) {
            assert_eq!(read(id).unwrap(), (name.to_string(), made.id.clone(), content.to_vec()));
        }

        let trashed = crate::ops::trash::EntryId { id: template.clone() };
        crate::ops::trash::move_to_trash(&s.core, &s.ada, crate::ops::trash::EntryId { id: template.clone() }).unwrap();
        crate::ops::trash::delete_from_trash(&s.core, &s.ada, trashed).unwrap();

        for (id, (name, content)) in shown.iter().zip(expected) {
            assert_eq!(read(id).unwrap(), (name.to_string(), made.id.clone(), content.to_vec()));
        }
    }

    #[test]
    fn a_template_whose_attachment_is_over_the_limit_makes_no_page() {
        let s = setup();
        let template = page(&s.core, &s.ada, &s.engineering, "Incident", "Steps");
        attach(&s.core, &s.ada, &template, "big.bin", b"too large");
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();
        let mut core = s.core;
        core.core.set_attachment_limit(4);

        let refused = from_template(&core, &s.ken, &s.engineering, "Outage", &template).unwrap_err();

        assert_eq!(refused.kind(), "invalid_input");
        assert!(refused.message().contains("big.bin"), "{}", refused.message());
        let tree = get_tree(&core, &s.ken, TreeOfArea { area_id: s.engineering }).unwrap().output;
        assert_eq!(tree.entries.iter().map(|entry| entry.title.as_str()).collect::<Vec<_>>(), ["Incident"]);
    }

    /// Everything of an Area that a Page made in it would add to: its tree
    /// and Trash, and the Pages, Versions, Attachments and Tags stored for
    /// the whole Turtle, with the Attachment files on disk and what search
    /// finds.
    fn everything_there(s: &Setup) -> serde_json::Value {
        let tree = get_tree(&s.core, &s.ada, TreeOfArea { area_id: s.engineering.clone() }).unwrap().output;
        let trash = crate::ops::trash::get_trash(&s.core, &s.ada, crate::ops::trash::TrashOfArea { area_id: s.engineering.clone() }).unwrap().output;
        let count = |table: &str| s.core.db().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get::<_, i64>(0)).unwrap();
        let stored = ["nodes", "pages", "versions", "version_authors", "attachments", "page_tags"].map(|table| (table, count(table)));
        let mut files: Vec<String> = std::fs::read_dir(s.core.attachments_dir())
            .map(|dir| dir.map(|file| file.unwrap().file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        files.sort();
        s.core.catch_up_search().unwrap();
        let query = crate::ops::search::SearchQuery { query: "Outage".into(), area_id: None, limit: None };
        let found = crate::ops::search::search(&s.core, &s.ada, query).unwrap().output;
        json!({
            "tree": tree.entries.iter().map(|entry| (&entry.title, entry.children.len())).collect::<Vec<_>>(),
            "trash": trash.entries.len(),
            "stored": stored,
            "files": files,
            "found": found.results.iter().map(|result| &result.title).collect::<Vec<_>>(),
        })
    }

    #[test]
    fn a_page_from_a_template_is_there_whole_or_not_at_all_when_a_step_fails() {
        // What the Template gives is stored in these tables, in this order.
        for failing in ["attachments", "page_tags", "pages", "versions", "version_authors"] {
            let s = setup();
            let template = page(&s.core, &s.ada, &s.engineering, "Runbook", "");
            let diagram = attach(&s.core, &s.ada, &template, "diagram.png", b"a diagram");
            let markdown = format!("Steps\n\n![Flow](/api/attachments/{diagram})\n");
            crate::ops::content::replace_page(&s.core, &s.ada, crate::ops::content::NewContent { page_id: template.clone(), markdown }).unwrap();
            add_tag(&s.core, &s.ada, PageTag { page_id: template.clone(), tag: "ops".into() }).unwrap();
            mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();
            let before = everything_there(&s);
            // The database refuses the step, as a full disk would.
            let refuse = format!("CREATE TRIGGER refuse BEFORE INSERT ON {failing} BEGIN SELECT RAISE(ABORT, 'refused for the test'); END");
            s.core.db().execute_batch(&refuse).unwrap();

            let refused = from_template(&s.core, &s.ken, &s.engineering, "Outage", &template).unwrap_err();

            assert_eq!(refused.kind(), "internal", "{failing}");
            s.core.db().execute_batch("DROP TRIGGER refuse").unwrap();
            assert_eq!(everything_there(&s), before, "after {failing} failed");
            // Nothing is left in the way of the next try.
            let made = from_template(&s.core, &s.ken, &s.engineering, "Outage", &template).unwrap();
            assert!(markdown_of(&s.core, &s.ken, &made.id).starts_with("Steps\n"));
        }
    }

    #[test]
    fn an_area_is_offered_its_own_templates_and_those_of_the_workspace_its_caller_can_read() {
        let s = setup();
        let ours = page(&s.core, &s.ada, &s.engineering, "Runbook", "");
        let theirs = page(&s.core, &s.ada, &s.sales, "Offer", "");
        let everyones = page(&s.core, &s.ada, &s.sales, "Decision record", "");
        let unmarked = page(&s.core, &s.ada, &s.engineering, "Notes", "");
        mark(&s.core, &s.ada, &ours, Some(TemplateFor::Area)).unwrap();
        mark(&s.core, &s.ada, &theirs, Some(TemplateFor::Area)).unwrap();
        mark(&s.core, &s.ada, &everyones, Some(TemplateFor::Workspace)).unwrap();

        // Ken cannot read Sales, so its Workspace-wide Template is not his to see.
        assert_eq!(offered_titles(&s.core, &s.ken, &s.engineering), [("Runbook".into(), TemplateFor::Area)]);
        give_role(&s.core, &s.sales, &s.ken, Role::Read);
        assert_eq!(
            offered_titles(&s.core, &s.ken, &s.engineering),
            [("Runbook".into(), TemplateFor::Area), ("Decision record".into(), TemplateFor::Workspace)]
        );
        assert_eq!(
            offered_titles(&s.core, &s.ada, &s.sales),
            [("Offer".into(), TemplateFor::Area), ("Decision record".into(), TemplateFor::Workspace)]
        );
        // A Template of another Area, or a Page that is none, is no Template here.
        for not_offered in [&theirs, &unmarked] {
            let refused = from_template(&s.core, &s.ada, &s.engineering, "New", not_offered).unwrap_err();
            assert_eq!((refused.kind(), refused.message()), ("not_found", NO_SUCH_TEMPLATE), "{not_offered}");
        }
    }

    #[test]
    fn a_template_the_caller_cannot_read_cannot_be_told_from_one_that_does_not_exist() {
        let s = setup();
        let hidden = page(&s.core, &s.ada, &s.sales, "Decision record", "");
        mark(&s.core, &s.ada, &hidden, Some(TemplateFor::Workspace)).unwrap();

        assert!(offered_titles(&s.core, &s.ken, &s.engineering).is_empty());
        let refused = from_template(&s.core, &s.ken, &s.engineering, "New", &hidden).unwrap_err();
        let missing = from_template(&s.core, &s.ken, &s.engineering, "New", "0123456789abcdef0123456789abcdef").unwrap_err();
        assert_eq!((refused.kind(), refused.message()), (missing.kind(), missing.message()));
        assert_eq!(refused.kind(), "not_found");
        let marking = mark(&s.core, &s.ken, &hidden, None).unwrap_err();
        assert_eq!(marking.kind(), "not_found");
    }

    #[test]
    fn making_a_page_from_a_template_needs_write_where_it_goes() {
        let s = setup();
        let template = page(&s.core, &s.ada, &s.engineering, "Runbook", "Steps");
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();

        let refused = from_template(&s.core, &s.dennis, &s.engineering, "Mine", &template).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        let both = NewPage { entry: at_top(&s.engineering, "Both"), markdown: Some("Text".into()), template_id: Some(template) };
        assert_eq!(create_page(&s.core, &s.ken, both).unwrap_err().kind(), "invalid_input");
    }

    #[test]
    fn who_may_mark_a_template_for_its_area_and_for_the_whole_workspace() {
        let s = setup();
        let runbook = page(&s.core, &s.ada, &s.engineering, "Runbook", "");
        let outsider = member(&s.core, "Linus", false);
        let area = Some(TemplateFor::Area);
        let workspace = Some(TemplateFor::Workspace);

        assert_eq!(mark(&s.core, &s.dennis, &runbook, area).unwrap_err().kind(), "not_permitted");
        assert_eq!(mark(&s.core, &outsider, &runbook, area).unwrap_err().kind(), "not_found");
        assert_eq!(mark(&s.core, &Principal::Anonymous, &runbook, area).unwrap_err().kind(), "not_permitted");
        assert_eq!(mark(&s.core, &s.ken, &runbook, workspace).unwrap_err().kind(), "not_permitted");
        assert_eq!(mark(&s.core, &s.ken, &runbook, area).unwrap().template, area);
        assert_eq!(mark(&s.core, &s.ada, &runbook, workspace).unwrap().template, workspace);
        // Only a Workspace Admin undoes what only they can do.
        assert_eq!(mark(&s.core, &s.ken, &runbook, None).unwrap_err().kind(), "not_permitted");
        assert_eq!(mark(&s.core, &s.ada, &runbook, None).unwrap().template, None);

        let personal = personal_area(&s.core, &s.ada);
        let own = page(&s.core, &s.ada, &personal, "My template", "");
        assert_eq!(mark(&s.core, &s.ada, &own, workspace).unwrap_err().kind(), "not_permitted");
        assert_eq!(mark(&s.core, &s.ada, &own, area).unwrap().template, area);
    }

    #[test]
    fn a_page_and_the_tree_tell_whether_a_page_is_a_template() {
        let s = setup();
        let runbook = page(&s.core, &s.ada, &s.engineering, "Runbook", "");
        mark(&s.core, &s.ken, &runbook, Some(TemplateFor::Area)).unwrap();

        let opened = tree::get_page(&s.core, &s.dennis, PageId { id: runbook.clone() }).unwrap().output;
        assert_eq!(opened.template, Some(TemplateFor::Area));
        let tree = get_tree(&s.core, &s.dennis, TreeOfArea { area_id: s.engineering.clone() }).unwrap().output;
        assert_eq!(tree.entries[0].template, Some(TemplateFor::Area));
    }

    #[test]
    fn a_template_in_the_trash_is_not_offered_until_it_is_restored() {
        let s = setup();
        let runbook = page(&s.core, &s.ada, &s.engineering, "Runbook", "");
        mark(&s.core, &s.ada, &runbook, Some(TemplateFor::Area)).unwrap();

        crate::ops::trash::move_to_trash(&s.core, &s.ada, crate::ops::trash::EntryId { id: runbook.clone() }).unwrap();
        assert!(offered_titles(&s.core, &s.ken, &s.engineering).is_empty());
        assert_eq!(from_template(&s.core, &s.ken, &s.engineering, "New", &runbook).unwrap_err().kind(), "not_found");

        crate::ops::trash::restore_from_trash(&s.core, &s.ada, crate::ops::trash::EntryId { id: runbook.clone() }).unwrap();
        assert_eq!(offered_titles(&s.core, &s.ken, &s.engineering), [("Runbook".into(), TemplateFor::Area)]);
        assert!(from_template(&s.core, &s.ken, &s.engineering, "New", &runbook).is_ok());
    }

    #[test]
    fn a_moved_template_is_one_of_the_area_it_is_in_now_and_of_a_personal_area_only() {
        let s = setup();
        let runbook = page(&s.core, &s.ada, &s.engineering, "Runbook", "");
        let record = page(&s.core, &s.ada, &s.engineering, "Decision record", "");
        mark(&s.core, &s.ada, &runbook, Some(TemplateFor::Area)).unwrap();
        mark(&s.core, &s.ada, &record, Some(TemplateFor::Workspace)).unwrap();
        let move_to = |id: &str, area_id: &str| {
            let to = crate::ops::moves::Place { area_id: area_id.into(), parent_id: None, before_id: None };
            crate::ops::moves::move_entry(&s.core, &s.ada, crate::ops::moves::MoveEntry { id: id.into(), to }).unwrap();
        };

        move_to(&runbook, &s.sales);
        assert_eq!(offered_titles(&s.core, &s.ada, &s.sales), [("Runbook".into(), TemplateFor::Area), ("Decision record".into(), TemplateFor::Workspace)]);
        assert_eq!(offered_titles(&s.core, &s.ada, &s.engineering), [("Decision record".into(), TemplateFor::Workspace)]);

        let personal = personal_area(&s.core, &s.ada);
        move_to(&record, &personal);
        assert_eq!(offered_titles(&s.core, &s.ada, &personal), [("Decision record".into(), TemplateFor::Area)]);
        assert!(offered_titles(&s.core, &s.ada, &s.engineering).is_empty());
    }

    fn choose(core: &Core, by: &Principal, area_id: &str, template_id: Option<&str>) -> Result<Area, OpError> {
        let input = DefaultTemplate { area_id: area_id.into(), template_id: template_id.map(Into::into) };
        set_default_template(core, by, input).map(|reply| reply.output)
    }

    /// The Area's default Template as `to` is told it: by the Area, and by
    /// the Templates offered there, which agree.
    fn default_for(core: &Core, to: &Principal, area_id: &str) -> Option<String> {
        let told = areas::get_area(core, to, areas::AreaId { id: area_id.into() }).unwrap().output.default_template_id;
        let listed = list_templates(core, to, TemplatesOfArea { area_id: area_id.into() }).unwrap().output.templates;
        let marked: Vec<String> = listed.into_iter().filter(|template| template.is_default).map(|template| template.id).collect();
        assert_eq!(marked, told.clone().into_iter().collect::<Vec<_>>(), "list_templates and the Area agree");
        told
    }

    #[test]
    fn an_admin_of_an_area_chooses_its_default_template_and_clears_it() {
        let s = setup();
        let runbook = page(&s.core, &s.ada, &s.engineering, "Runbook", "");
        mark(&s.core, &s.ada, &runbook, Some(TemplateFor::Area)).unwrap();
        assert_eq!(default_for(&s.core, &s.ken, &s.engineering), None);

        // Write is not enough, and an Area out of reach is not found.
        assert_eq!(choose(&s.core, &s.ken, &s.engineering, Some(&runbook)).unwrap_err().kind(), "not_permitted");
        assert_eq!(choose(&s.core, &s.dennis, &s.engineering, None).unwrap_err().kind(), "not_permitted");
        assert_eq!(choose(&s.core, &s.ken, &s.sales, Some(&runbook)).unwrap_err().kind(), "not_found");
        assert_eq!(choose(&s.core, &Principal::Anonymous, &s.engineering, None).unwrap_err().kind(), "not_permitted");
        assert_eq!(default_for(&s.core, &s.ken, &s.engineering), None);

        give_role(&s.core, &s.engineering, &s.ken, Role::Admin);
        let chosen = choose(&s.core, &s.ken, &s.engineering, Some(&runbook)).unwrap();
        assert_eq!(chosen.default_template_id, Some(runbook.clone()));
        // Everyone who can read the Template is told, in the Area and in the list of Areas.
        assert_eq!(default_for(&s.core, &s.dennis, &s.engineering), Some(runbook.clone()));
        let listed = areas::list_areas(&s.core, &s.dennis, crate::ops::accounts::Nothing {}).unwrap().output.areas;
        let engineering = listed.iter().find(|area| area.id == s.engineering).unwrap();
        assert_eq!(engineering.default_template_id, Some(runbook.clone()));
        assert_eq!(default_for(&s.core, &s.ada, &s.sales), None, "another Area has its own");

        assert_eq!(choose(&s.core, &s.ken, &s.engineering, None).unwrap().default_template_id, None);
        assert_eq!(default_for(&s.core, &s.dennis, &s.engineering), None);
    }

    #[test]
    fn the_default_is_one_of_the_templates_offered_in_the_area() {
        let s = setup();
        let theirs = page(&s.core, &s.ada, &s.sales, "Offer", "");
        let everyones = page(&s.core, &s.ada, &s.sales, "Decision record", "");
        let unmarked = page(&s.core, &s.ada, &s.engineering, "Notes", "");
        mark(&s.core, &s.ada, &theirs, Some(TemplateFor::Area)).unwrap();
        mark(&s.core, &s.ada, &everyones, Some(TemplateFor::Workspace)).unwrap();

        // A Template of another Area, a Page that is none and one that does not exist answer alike.
        for not_offered in [theirs.as_str(), unmarked.as_str(), "0123456789abcdef0123456789abcdef"] {
            let refused = choose(&s.core, &s.ada, &s.engineering, Some(not_offered)).unwrap_err();
            assert_eq!((refused.kind(), refused.message()), ("not_found", NO_SUCH_TEMPLATE), "{not_offered}");
        }
        // So does one the Admin choosing cannot read: Ken does not reach Sales.
        give_role(&s.core, &s.engineering, &s.ken, Role::Admin);
        let hidden = choose(&s.core, &s.ken, &s.engineering, Some(&everyones)).unwrap_err();
        assert_eq!((hidden.kind(), hidden.message()), ("not_found", NO_SUCH_TEMPLATE));
        assert_eq!(default_for(&s.core, &s.ada, &s.engineering), None);

        // A Template of the whole Workspace can be the default of any Area.
        choose(&s.core, &s.ada, &s.engineering, Some(&everyones)).unwrap();
        assert_eq!(default_for(&s.core, &s.ada, &s.engineering), Some(everyones.clone()));
        // Someone who cannot read it has no default, and is not told there is one.
        assert_eq!(default_for(&s.core, &s.ken, &s.engineering), None);
        give_role(&s.core, &s.sales, &s.ken, Role::Read);
        assert_eq!(default_for(&s.core, &s.ken, &s.engineering), Some(everyones));
    }

    #[test]
    fn a_member_chooses_the_default_template_of_their_personal_area() {
        let s = setup();
        let personal = personal_area(&s.core, &s.ken);
        let own = page(&s.core, &s.ken, &personal, "Journal", "");
        mark(&s.core, &s.ken, &own, Some(TemplateFor::Area)).unwrap();

        assert_eq!(choose(&s.core, &s.ken, &personal, Some(&own)).unwrap().default_template_id, Some(own.clone()));
        assert_eq!(default_for(&s.core, &s.ken, &personal), Some(own));
        // Nobody else reaches it, a Workspace Admin neither.
        assert_eq!(choose(&s.core, &s.ada, &personal, None).unwrap_err().kind(), "not_found");
    }

    #[test]
    fn the_default_stops_holding_when_the_template_is_unmarked_moved_away_or_in_the_trash() {
        let s = setup();
        let runbook = page(&s.core, &s.ada, &s.engineering, "Runbook", "");
        mark(&s.core, &s.ada, &runbook, Some(TemplateFor::Area)).unwrap();
        choose(&s.core, &s.ada, &s.engineering, Some(&runbook)).unwrap();
        let holds = || default_for(&s.core, &s.ken, &s.engineering);
        let move_to = |area_id: &str| {
            let to = crate::ops::moves::Place { area_id: area_id.into(), parent_id: None, before_id: None };
            crate::ops::moves::move_entry(&s.core, &s.ada, crate::ops::moves::MoveEntry { id: runbook.clone(), to }).unwrap();
        };
        let entry = || crate::ops::trash::EntryId { id: runbook.clone() };

        mark(&s.core, &s.ada, &runbook, None).unwrap();
        assert_eq!(holds(), None, "unmarked");
        mark(&s.core, &s.ada, &runbook, Some(TemplateFor::Area)).unwrap();
        assert_eq!(holds(), Some(runbook.clone()));

        move_to(&s.sales);
        assert_eq!(holds(), None, "moved to another Area");
        assert_eq!(default_for(&s.core, &s.ada, &s.sales), None, "and not the default where it is now");
        move_to(&s.engineering);
        assert_eq!(holds(), Some(runbook.clone()));

        crate::ops::trash::move_to_trash(&s.core, &s.ada, entry()).unwrap();
        assert_eq!(holds(), None, "in the Trash");
        crate::ops::trash::restore_from_trash(&s.core, &s.ada, entry()).unwrap();
        assert_eq!(holds(), Some(runbook.clone()));

        crate::ops::trash::move_to_trash(&s.core, &s.ada, entry()).unwrap();
        crate::ops::trash::delete_from_trash(&s.core, &s.ada, entry()).unwrap();
        assert_eq!(holds(), None, "deleted for good");
    }

    #[test]
    fn create_page_without_a_template_makes_an_empty_page_also_where_a_default_is_chosen() {
        let s = setup();
        let runbook = page(&s.core, &s.ada, &s.engineering, "Runbook", "Steps\n");
        mark(&s.core, &s.ada, &runbook, Some(TemplateFor::Area)).unwrap();
        choose(&s.core, &s.ada, &s.engineering, Some(&runbook)).unwrap();

        let input = json!({"area_id": s.engineering, "title": "By an Agent"});
        let made = catalogue().call(&s.core, &s.ken, "create_page", input).unwrap().output;

        assert_eq!(markdown_of(&s.core, &s.ken, made["id"].as_str().unwrap()), "");
        // The Area tells an Agent the default, which it then names itself.
        let area = catalogue().call(&s.core, &s.ken, "get_area", json!({"id": s.engineering})).unwrap().output;
        assert_eq!(area["default_template_id"], json!(runbook));
        let input = json!({"area_id": s.engineering, "title": "From the default", "template_id": area["default_template_id"]});
        let made = catalogue().call(&s.core, &s.ken, "create_page", input).unwrap().output;
        assert_eq!(markdown_of(&s.core, &s.ken, made["id"].as_str().unwrap()), "Steps\n");
    }

    const WITH_PLACEHOLDERS: &str = "# Meeting on :placeholder[Today's date]{fill=date}\n\nMinutes by :placeholder[Your name]{fill=creator}, :placeholder[Date]{fill=date}\n\n| When | Who |\n| --- | --- |\n| :placeholder[Today's date]{fill=date} | :placeholder[Your name]{fill=creator} |\n";

    fn speaks(core: &Core, member: &Principal, language: InterfaceLanguage) {
        crate::ops::accounts::set_language(core, member, crate::ops::accounts::LanguageChoice { language: Some(language) }).unwrap();
    }

    #[test]
    fn placeholders_become_todays_date_and_the_creators_name_as_plain_text() {
        let s = setup();
        let template = page(&s.core, &s.ada, &s.engineering, "Meeting", WITH_PLACEHOLDERS);
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();
        // The Template keeps its placeholders, exactly as written.
        assert_eq!(markdown_of(&s.core, &s.ada, &template), WITH_PLACEHOLDERS);

        // The test clock stands at 14 November 2023, and moves on a day.
        let first = from_template(&s.core, &s.ken, &s.engineering, "Weekly", &template).unwrap();
        s.core.advance(86_400);
        let second = from_template(&s.core, &s.ada, &s.engineering, "Retro", &template).unwrap();

        assert_eq!(
            markdown_of(&s.core, &s.ken, &first.id),
            "# Meeting on 14 November 2023\n\nMinutes by Ken, 14 November 2023\n\n| When | Who |\n| --- | --- |\n| 14 November 2023 | Ken |\n"
        );
        assert_eq!(
            markdown_of(&s.core, &s.ken, &second.id),
            "# Meeting on 15 November 2023\n\nMinutes by Ada, 15 November 2023\n\n| When | Who |\n| --- | --- |\n| 15 November 2023 | Ada |\n"
        );
        assert_eq!(markdown_of(&s.core, &s.ada, &template), WITH_PLACEHOLDERS, "the Template is as it was");
    }

    #[test]
    fn the_date_is_written_in_the_language_the_creator_chose() {
        let s = setup();
        let template = page(&s.core, &s.ada, &s.engineering, "Meeting", "On :placeholder[Today's date]{fill=date}\n");
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();
        let made = |by: &Principal| markdown_of(&s.core, by, &from_template(&s.core, by, &s.engineering, "Weekly", &template).unwrap().id);

        speaks(&s.core, &s.ken, InterfaceLanguage::De);
        assert_eq!(made(&s.ken), "On 14. November 2023\n");
        speaks(&s.core, &s.ken, InterfaceLanguage::En);
        assert_eq!(made(&s.ken), "On 14 November 2023\n");
        // Ada chose none, and follows her browser.
        assert_eq!(made(&s.ada), "On 14 November 2023\n");
    }

    #[test]
    fn a_placeholder_turtle_does_not_know_stays_and_other_content_is_copied_exactly() {
        let s = setup();
        let unknown = "Due :placeholder[Next Friday]{fill=friday}, by :placeholder[Someone], see :acme.placeholder[x]{fill=date} and :status[DRAFT]{color=yellow}\n";
        let template = page(&s.core, &s.ada, &s.engineering, "Task", unknown);
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();

        let made = from_template(&s.core, &s.ken, &s.engineering, "Mine", &template).unwrap();

        assert_eq!(markdown_of(&s.core, &s.ken, &made.id), unknown);
        // A Template without placeholders gives an exact copy.
        let plain = page(&s.core, &s.ada, &s.engineering, "Plain", MEETING);
        mark(&s.core, &s.ada, &plain, Some(TemplateFor::Area)).unwrap();
        let copy = from_template(&s.core, &s.ken, &s.engineering, "Copy", &plain).unwrap();
        assert_eq!(markdown_of(&s.core, &s.ken, &copy.id), MEETING);
    }

    #[test]
    fn a_page_not_made_from_a_template_keeps_its_placeholders() {
        let s = setup();
        let written = "On :placeholder[Today's date]{fill=date} by :placeholder[Your name]{fill=creator}\n";

        let made = page(&s.core, &s.ken, &s.engineering, "Notes", written);

        assert_eq!(markdown_of(&s.core, &s.ken, &made), written);
    }

    #[test]
    fn an_agent_making_a_page_is_named_as_its_changes_are() {
        let s = setup();
        let template = page(&s.core, &s.ada, &s.engineering, "Report", ":placeholder[Your name]{fill=creator} on :placeholder[Today's date]{fill=date}\n");
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();
        speaks(&s.core, &s.ken, InterfaceLanguage::De);
        // An Agent acting for Ken through his Token, as MCP calls create_page.
        let token = crate::ops::tokens::create_token(&s.core, &s.ken, serde_json::from_value(json!({"name": "Claude on Ken's laptop"})).unwrap()).unwrap().output;
        let for_ken = crate::ops::tokens::principal_for_token(&s.core, &token.value).unwrap().unwrap();
        let input = json!({"area_id": s.engineering, "title": "By Claude", "template_id": template});

        let made = catalogue().call(&s.core, &for_ken, "create_page", input).unwrap().output;

        assert_eq!(markdown_of(&s.core, &s.ken, made["id"].as_str().unwrap()), "Claude on Ken's laptop on 14. November 2023\n");
    }

    #[test]
    fn people_with_the_page_open_are_told_whenever_its_template_mark_changes() {
        let s = setup();
        let record = page(&s.core, &s.ada, &s.engineering, "Decision record", "");
        let mut frames = s.core.live().open(&record).unwrap().frames.subscribe();

        mark(&s.core, &s.ken, &record, Some(TemplateFor::Area)).unwrap();
        mark(&s.core, &s.ada, &record, Some(TemplateFor::Workspace)).unwrap();
        // Moved into a Personal Area, it is a Template of that Area only.
        let to = crate::ops::moves::Place { area_id: personal_area(&s.core, &s.ada), parent_id: None, before_id: None };
        crate::ops::moves::move_entry(&s.core, &s.ada, crate::ops::moves::MoveEntry { id: record.clone(), to }).unwrap();
        mark(&s.core, &s.ada, &record, None).unwrap();
        // A refused change tells nobody anything.
        mark(&s.core, &s.dennis, &record, Some(TemplateFor::Area)).unwrap_err();

        let mut sent = Vec::new();
        while let Ok((from, frame)) = frames.try_recv() {
            if frame[0] == crate::live::FRAME_TEMPLATE {
                assert_eq!(from, crate::live::FROM_TURTLE);
                sent.push(serde_json::from_slice::<serde_json::Value>(&frame[1..]).unwrap());
            }
        }
        assert_eq!(sent, [json!("area"), json!("workspace"), json!("area"), json!(null)]);
    }

    #[test]
    fn an_agent_makes_a_page_from_a_template_with_a_token_that_may_write_and_not_with_a_read_only_one() {
        let s = setup();
        let template = page(&s.core, &s.ada, &s.engineering, "Runbook", "Steps\n");
        mark(&s.core, &s.ada, &template, Some(TemplateFor::Area)).unwrap();
        let through = |read_only: bool| Principal::Member {
            id: "member-ken".into(),
            workspace_admin: false,
            session: None,
            token: Some(TokenLimits { id: "token".into(), read_only, areas: None }),
        };
        let input = json!({"area_id": s.engineering, "title": "By Claude", "template_id": template});

        let listed = catalogue().call(&s.core, &through(true), "list_templates", json!({"area_id": s.engineering})).unwrap().output;
        assert_eq!(listed["templates"][0]["id"], json!(template));
        let refused = catalogue().call(&s.core, &through(true), "create_page", input.clone()).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        let made = catalogue().call(&s.core, &through(false), "create_page", input).unwrap().output;
        assert_eq!(markdown_of(&s.core, &s.ken, made["id"].as_str().unwrap()), "Steps\n");
    }
}
