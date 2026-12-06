//! Page links and Mentions in content: a Page link is shown with that Page's
//! current title to whoever may read it, and with nothing to anyone else; a
//! Mention with the person's current name to whoever reads the content.

use super::areas;
use crate::markdown::Linked;
use super::permissions;
use super::tree::Kind;
use super::{Catalogue, Core, OpResult, Principal};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue
        .add(
            "get_page_titles",
            "Gets the current titles of the given Pages, as Page links show them. A Page the caller cannot read, or that is in the Trash, is left out, so its link shows no title.",
            get_page_titles,
        )
        .changes = false;
    catalogue
        .add(
            "list_backlinks",
            "Lists the Pages that link to the given Page in their content or in a Comment, its Backlinks, in the order of their titles: each once, with its Area, and saying when the link is only in a Comment. Only Pages the caller can read are listed, and none in the Trash; a link in a code block, in a resolved Thread or in a deleted Comment does not count. The list follows the content and the Comments within a few seconds of a change.",
            list_backlinks,
        )
        .changes = false;
}

/// The most Pages one call asks about, a generous number for one Page's links.
const MAX_PAGES: usize = 500;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PagesToTitle {
    /// The IDs of the Pages, as Page links name them. Only the first 500 count.
    pub page_ids: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PageTitles {
    /// The Pages the caller can read, in the order they were asked for, each once.
    pub pages: Vec<PageTitle>,
}

#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PageTitle {
    pub id: String,
    pub title: String,
}

pub fn get_page_titles(core: &Core, principal: &Principal, input: PagesToTitle) -> OpResult<PageTitles> {
    areas::reading(principal)?;
    let db = core.db();
    let mut pages: Vec<PageTitle> = Vec::new();
    for id in input.page_ids.into_iter().take(MAX_PAGES) {
        if pages.iter().any(|page| page.id == id) {
            continue;
        }
        if let Some(title) = readable_title(&db, principal, &id)? {
            pages.push(PageTitle { id, title });
        }
    }
    Ok(PageTitles { pages }.into())
}

/// The most Backlinks one call lists.
const MAX_BACKLINKS: usize = 500;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BacklinksOfPage {
    /// The ID of the Page that is linked to.
    pub page_id: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Backlinks {
    /// The Pages the caller can read that link to the Page, in the order of
    /// their titles, at most 500.
    pub pages: Vec<Backlink>,
}

/// A Page whose content or Comments link to the Page asked about.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Backlink {
    /// The ID of the linking Page, which opens with `get_page`.
    pub id: String,
    pub title: String,
    /// The Area the linking Page is in.
    pub area: areas::Area,
    /// Whether the link is in none of the Page's content, only in a Comment
    /// of an open Thread, which `list_comments` shows.
    pub only_in_comments: bool,
}

pub fn list_backlinks(core: &Core, principal: &Principal, input: BacklinksOfPage) -> OpResult<Backlinks> {
    areas::reading(principal)?;
    // A Share Link shows its Pages, not who links to them from elsewhere.
    if matches!(principal, Principal::ShareReader { .. }) {
        return Err(super::OpError::NotPermitted("Sign in first.".into()));
    }
    let readable = {
        let db = core.db();
        super::tree::readable_entry(&db, principal, &input.page_id, Some(Kind::Page))?;
        permissions::readable_through(&db, principal)?
    };
    // The index knows which Pages link where, and keeps out what the caller
    // cannot read; the database has the last word on each. When it drops
    // some, the index is asked for more, so the list is not cut short while
    // readable Backlinks are left.
    // Nobody reads Comments without an account, so in a Public Turtle a link
    // in one leaves no trace either.
    let with_comments = super::comments::readable_by(principal);
    let mut asked = MAX_BACKLINKS;
    loop {
        let linking = core.search.linking_to(&input.page_id, &readable, with_comments, asked)?;
        let exhausted = linking.len() < asked;
        let mut pages = readable_backlinks(&core.db(), principal, linking)?;
        if pages.len() >= MAX_BACKLINKS || exhausted {
            pages.truncate(MAX_BACKLINKS);
            return Ok(Backlinks { pages }.into());
        }
        asked *= 2;
    }
}

/// The linking Pages the principal may read, in the order given. Hidden like
/// any other Page: also one put in the Trash or out of reach since it was
/// indexed.
fn readable_backlinks(db: &Connection, principal: &Principal, linking: Vec<crate::search::Linking>) -> Result<Vec<Backlink>, super::OpError> {
    let mut pages = Vec::new();
    for crate::search::Linking { page_id: id, only_in_comments } in linking {
        let Some(title) = readable_title(db, principal, &id)? else { continue };
        let area_id: String = db.query_row("SELECT area_id FROM nodes WHERE id = ?1", [&id], |row| row.get(0))?;
        let area = match areas::readable_area(db, principal, &area_id) {
            Ok(area) => area,
            Err(super::OpError::NotFound(_)) => continue,
            Err(error) => return Err(error),
        };
        pages.push(Backlink { id, title, area, only_in_comments });
    }
    Ok(pages)
}

/// The title a Page link to the given Page shows the principal: the Page's
/// current title, or None when they cannot read it, it is in the Trash, or
/// there is no such Page.
pub(super) fn readable_title(db: &Connection, principal: &Principal, page_id: &str) -> rusqlite::Result<Option<String>> {
    let title: Option<String> = db
        .query_row(
            "SELECT title FROM nodes WHERE id = ?1 AND kind = ?2",
            rusqlite::params![page_id, Kind::Page.stored()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(title) = title else { return Ok(None) };
    // role_on leaves out what is in the Trash.
    Ok(permissions::role_on(db, principal, page_id)?.map(|_| title))
}

/// The titles the principal may see of the Pages some content links to, by
/// ID; a Page they may not see is left out.
pub(super) fn linked_titles(
    core: &Core,
    principal: &Principal,
    blocks: &[crate::model::Block],
) -> rusqlite::Result<std::collections::HashMap<String, String>> {
    let db = core.db();
    let mut titles = std::collections::HashMap::new();
    for page_id in crate::model::linked_pages(blocks) {
        if let Some(title) = readable_title(&db, principal, &page_id)? {
            titles.insert(page_id, title);
        }
    }
    Ok(titles)
}

/// What a link to a Page shows someone who cannot read it, or when it is in
/// the Trash, instead of its title.
pub(super) const NO_ACCESS: &str = "No access";

/// What the Page links and Mentions of some content show the principal.
pub(super) struct Shown {
    titles: std::collections::HashMap<String, String>,
    names: std::collections::HashMap<String, String>,
    /// Whether a link to a Page the principal cannot read shows nothing
    /// rather than NO_ACCESS.
    leave_out_unreadable: bool,
}

impl Shown {
    pub(super) fn of(core: &Core, principal: &Principal, blocks: &[crate::model::Block]) -> rusqlite::Result<Shown> {
        Ok(Shown { titles: linked_titles(core, principal, blocks)?, names: mentioned_names(core, blocks)?, leave_out_unreadable: false })
    }

    /// A Page link's title as `readable_title` gives it, or NO_ACCESS, or a
    /// Mentioned person's current name. An import does not keep the text of a
    /// Page link, so NO_ACCESS changes nothing an Export holds.
    pub(super) fn text(&self, linked: Linked) -> Option<String> {
        match linked {
            Linked::Page(page_id) if self.leave_out_unreadable => self.titles.get(page_id).cloned(),
            Linked::Page(page_id) => Some(self.titles.get(page_id).cloned().unwrap_or_else(|| NO_ACCESS.into())),
            Linked::Person(person_id) => self.names.get(person_id).cloned(),
        }
    }
}

/// The current names of the people some content mentions, by ID, for a
/// reader of that content: a Mention shows its name to whoever may read the
/// content it is in, whether or not they may see the Profile, and the
/// caller has checked that. An ID that names no Member or Guest is left out.
pub(super) fn mentioned_names(
    core: &Core,
    blocks: &[crate::model::Block],
) -> rusqlite::Result<std::collections::HashMap<String, String>> {
    let db = core.db();
    let mut names = std::collections::HashMap::new();
    for person_id in crate::model::mentioned_people(blocks) {
        if let Some(name) = super::profiles::name_of(&db, &person_id)? {
            names.insert(person_id, name);
        }
    }
    Ok(names)
}

/// The Markdown of some content as the principal sees it, each Page link
/// and Mention with the text `Shown` gives it.
pub(super) fn markdown_for(core: &Core, principal: &Principal, blocks: &[crate::model::Block]) -> rusqlite::Result<String> {
    let shown = Shown::of(core, principal, blocks)?;
    Ok(crate::markdown::to_markdown_with_link_texts(blocks, &|linked| shown.text(linked)))
}

/// Content as Markdown for a page of a Public Turtle, where a link to a
/// Page nobody may read is left out rather than offered to follow.
pub(super) fn public_markdown_for(core: &Core, blocks: &[crate::model::Block]) -> rusqlite::Result<String> {
    readable_markdown_for(core, &Principal::PublicReader, blocks)
}

/// Content as Markdown for someone reading without an account, in a Public
/// Turtle or through a Share Link: a link to a Page they may not read shows
/// no title rather than one to follow.
pub(super) fn readable_markdown_for(core: &Core, principal: &Principal, blocks: &[crate::model::Block]) -> rusqlite::Result<String> {
    let shown = Shown { leave_out_unreadable: true, ..Shown::of(core, principal, blocks)? };
    Ok(crate::markdown::to_markdown_with_link_texts(blocks, &|linked| shown.text(linked)))
}

/// Stored Markdown, such as a Version's, as the principal sees it. Stored
/// Markdown holds no titles, so none is kept from the time it was written.
pub(super) fn stored_markdown_for(core: &Core, principal: &Principal, stored: &str) -> rusqlite::Result<String> {
    markdown_for(core, principal, &crate::markdown::from_markdown(stored))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::content::{get_page_markdown, replace_page, NewContent, OfPage};
    use crate::ops::permissions::Role;
    use crate::ops::testing::{fresh, give_role, member, personal_area};
    use crate::ops::trash::{move_to_trash, EntryId};
    use crate::ops::tree::{create_page, rename_page, NewEntry, RenameEntry};

    fn area(core: &Core, admin: &Principal, name: &str) -> String {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output.id
    }

    fn page(core: &Core, writer: &Principal, area_id: &str, title: &str) -> String {
        let input = NewEntry { area_id: area_id.into(), parent_id: None, title: title.into() };
        create_page(core, writer, input.into()).unwrap().output.id
    }

    fn markdown(core: &Core, reader: &Principal, page_id: &str) -> String {
        get_page_markdown(core, reader, OfPage { page_id: page_id.into() }).unwrap().output.markdown
    }

    fn write(core: &Core, writer: &Principal, page_id: &str, markdown: &str) {
        replace_page(core, writer, NewContent { page_id: page_id.into(), markdown: markdown.into() }).unwrap();
    }

    #[test]
    fn a_page_link_shows_the_current_title_and_follows_a_rename() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let handbook = page(&core, &grace, &engineering, "Handbook");
        let setup = page(&core, &grace, &engineering, "Setup");

        // Whatever the link said when written, it shows the Page's title.
        write(&core, &grace, &handbook, &format!("Read [the old name](turtle:{setup}) first."));
        assert_eq!(markdown(&core, &grace, &handbook), format!("Read [Setup](turtle:{setup}) first.\n"));

        rename_page(&core, &grace, RenameEntry { id: setup.clone(), title: "Getting started".into() }).unwrap();
        assert_eq!(markdown(&core, &grace, &handbook), format!("Read [Getting started](turtle:{setup}) first.\n"));
    }

    #[test]
    fn a_mention_is_written_with_the_current_name_whatever_it_said_and_whoever_reads_it() {
        use crate::ops::members::{deactivate_member, MemberId};
        use crate::ops::testing::guest;
        let core = fresh();
        let grace = member(&core, "Grace", true);
        member(&core, "Ken", false);
        let gus = guest(&core, "Gus");
        let engineering = area(&core, &grace, "Engineering");
        give_role(&core, &engineering, &gus, Role::Read);
        let handbook = page(&core, &grace, &engineering, "Handbook");

        write(&core, &grace, &handbook, "| Owner |\n| --- |\n| [@Kenny](turtle:member/member-ken) [@x](turtle:member/nobody) |");
        let expected = "| Owner |\n| --- |\n| [@Ken](turtle:member/member-ken) [@](turtle:member/nobody) |\n";
        assert_eq!(markdown(&core, &grace, &handbook), expected);
        // Ken shares no Area with Gus, so Gus may not see his Profile, but sees his name.
        assert_eq!(markdown(&core, &gus, &handbook), expected);

        deactivate_member(&core, &grace, MemberId { id: "member-ken".into() }).unwrap();
        assert_eq!(markdown(&core, &grace, &handbook), expected);
    }

    #[test]
    fn a_page_link_to_a_page_the_reader_cannot_read_or_in_the_trash_shows_no_title() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let engineering = area(&core, &grace, "Engineering");
        let secret_area = area(&core, &grace, "Board");
        give_role(&core, &engineering, &ken, Role::Read);
        let handbook = page(&core, &grace, &engineering, "Handbook");
        let secret = page(&core, &grace, &secret_area, "Layoffs");
        let old = page(&core, &grace, &engineering, "Old plan");
        write(&core, &grace, &handbook, &format!("[x](turtle:{secret}) [y](turtle:{old})"));

        assert_eq!(markdown(&core, &ken, &handbook), format!("[No access](turtle:{secret}) [Old plan](turtle:{old})\n"));
        move_to_trash(&core, &grace, EntryId { id: old.clone() }).unwrap();
        assert_eq!(markdown(&core, &ken, &handbook), format!("[No access](turtle:{secret}) [No access](turtle:{old})\n"));
        assert_eq!(markdown(&core, &grace, &handbook), format!("[Layoffs](turtle:{secret}) [No access](turtle:{old})\n"));
    }

    #[test]
    fn a_version_and_a_comparison_show_page_links_with_the_titles_the_reader_may_see() {
        use crate::ops::versions::{compare_versions, get_version, TwoVersions, VersionOfPage};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let engineering = area(&core, &grace, "Engineering");
        let secret_area = area(&core, &grace, "Board");
        give_role(&core, &engineering, &ken, Role::Read);
        let handbook = page(&core, &grace, &engineering, "Handbook");
        let setup = page(&core, &grace, &engineering, "Setup");
        let secret = page(&core, &grace, &secret_area, "Layoffs");
        write(&core, &grace, &handbook, &format!("[a](turtle:{setup})"));
        write(&core, &grace, &handbook, &format!("[a](turtle:{setup}) [b](turtle:{secret})"));

        let first = VersionOfPage { page_id: handbook.clone(), number: 1 };
        assert_eq!(get_version(&core, &ken, first).unwrap().output.markdown, format!("[Setup](turtle:{setup})\n"));
        let both = TwoVersions { page_id: handbook, from: 1, to: 2 };
        let lines: Vec<String> = compare_versions(&core, &ken, both).unwrap().output.lines.into_iter().map(|line| line.text).collect();
        assert_eq!(lines, [format!("[Setup](turtle:{setup})"), format!("[Setup](turtle:{setup}) [No access](turtle:{secret})")]);
    }

    #[test]
    fn page_titles_are_given_only_for_pages_the_caller_can_read() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let engineering = area(&core, &grace, "Engineering");
        let secret_area = area(&core, &grace, "Board");
        give_role(&core, &engineering, &ken, Role::Read);
        let setup = page(&core, &grace, &engineering, "Setup");
        let secret = page(&core, &grace, &secret_area, "Layoffs");
        let old = page(&core, &grace, &engineering, "Old plan");
        move_to_trash(&core, &grace, EntryId { id: old.clone() }).unwrap();
        let private = page(&core, &grace, &personal_area(&core, &grace), "Diary");
        let ada = member(&core, "Ada", true);

        let asked = vec![secret, setup.clone(), old, private.clone(), "no-such-page".into(), setup.clone()];
        let titles = |who: &Principal| get_page_titles(&core, who, PagesToTitle { page_ids: asked.clone() }).unwrap().output;

        assert_eq!(titles(&ken), PageTitles { pages: vec![PageTitle { id: setup.clone(), title: "Setup".into() }] });
        // A Workspace Admin sees every Area but the Personal Areas of others.
        let for_ada: Vec<String> = titles(&ada).pages.into_iter().map(|page| page.title).collect();
        assert_eq!(for_ada, ["Layoffs", "Setup"]);
        assert_eq!(titles(&grace).pages.len(), 3, "her own Diary too");
    }
    /// The titles of the Pages linking to a Page, once what was written is
    /// saved and the index has caught up.
    fn backlinks(core: &Core, reader: &Principal, page_id: &str) -> Vec<String> {
        core.save_changed_pages().unwrap();
        core.catch_up_search().unwrap();
        let listed = list_backlinks(core, reader, BacklinksOfPage { page_id: page_id.into() }).unwrap().output;
        listed.pages.into_iter().map(|page| page.title).collect()
    }

    #[test]
    fn a_page_lists_the_pages_that_link_to_it_and_follows_their_content() {
        use crate::ops::trash::restore_from_trash;
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        let handbook = page(&core, &grace, &engineering, "Handbook");
        let faq = page(&core, &grace, &engineering, "FAQ");
        let other = page(&core, &grace, &engineering, "Other");
        write(&core, &grace, &handbook, &format!("Read [Setup](turtle:{setup}), then [it](turtle:{setup}) again."));
        write(&core, &grace, &faq, &format!("- See [x](turtle:{setup})"));
        // A link in a code block is no link, and a Page does not list itself.
        write(&core, &grace, &other, &format!("```\n[x](turtle:{setup})\n```"));
        write(&core, &grace, &setup, &format!("[Here](turtle:{setup})"));

        assert_eq!(backlinks(&core, &grace, &setup), ["FAQ", "Handbook"]);
        assert!(backlinks(&core, &grace, &handbook).is_empty());

        write(&core, &grace, &faq, "Nothing to see.");
        assert_eq!(backlinks(&core, &grace, &setup), ["Handbook"]);

        move_to_trash(&core, &grace, EntryId { id: handbook.clone() }).unwrap();
        assert!(backlinks(&core, &grace, &setup).is_empty());
        restore_from_trash(&core, &grace, EntryId { id: handbook }).unwrap();
        assert_eq!(backlinks(&core, &grace, &setup), ["Handbook"]);
    }

    #[test]
    fn a_backlink_names_the_area_of_the_linking_page_and_follows_a_rename_and_a_move() {
        use crate::ops::moves::{move_entry, MoveEntry, Place};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let support = area(&core, &grace, "Support");
        let setup = page(&core, &grace, &engineering, "Setup");
        let faq = page(&core, &grace, &engineering, "FAQ");
        write(&core, &grace, &faq, &format!("[x](turtle:{setup})"));
        backlinks(&core, &grace, &setup);

        rename_page(&core, &grace, RenameEntry { id: faq.clone(), title: "Questions".into() }).unwrap();
        move_entry(&core, &grace, MoveEntry { id: faq.clone(), to: Place { area_id: support.clone(), parent_id: None, before_id: None } }).unwrap();
        core.catch_up_search().unwrap();
        let listed = list_backlinks(&core, &grace, BacklinksOfPage { page_id: setup }).unwrap().output.pages;
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].id.as_str(), listed[0].title.as_str()), (faq.as_str(), "Questions"));
        assert_eq!((listed[0].area.id.as_str(), listed[0].area.name.as_str()), (support.as_str(), "Support"));
    }

    #[test]
    fn a_linking_page_the_reader_cannot_read_is_not_listed() {
        use crate::ops::testing::guest;
        use crate::ops::tokens::{create_token, principal_for_token, NewToken};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let gus = guest(&core, "Gus");
        let engineering = area(&core, &grace, "Engineering");
        let board = area(&core, &grace, "Board");
        give_role(&core, &engineering, &ken, Role::Read);
        give_role(&core, &engineering, &gus, Role::Read);
        give_role(&core, &board, &ken, Role::Read);
        let setup = page(&core, &grace, &engineering, "Setup");
        let faq = page(&core, &grace, &engineering, "FAQ");
        let minutes = page(&core, &grace, &board, "Minutes");
        let diary = page(&core, &grace, &personal_area(&core, &grace), "Diary");
        for linking in [&faq, &minutes, &diary] {
            write(&core, &grace, linking, &format!("[x](turtle:{setup})"));
        }

        assert_eq!(backlinks(&core, &grace, &setup), ["Diary", "FAQ", "Minutes"]);
        assert_eq!(backlinks(&core, &ken, &setup), ["FAQ", "Minutes"]);
        assert_eq!(backlinks(&core, &gus, &setup), ["FAQ"]);
        // A Workspace Admin reads every Area but the Personal Areas of others.
        assert_eq!(backlinks(&core, &member(&core, "Ada", true), &setup), ["FAQ", "Minutes"]);

        let limited = NewToken { name: "Claude".into(), read_only: true, area_ids: Some(vec![engineering.clone()]), expires_at: None, agent_id: None };
        let value = create_token(&core, &ken, limited).unwrap().output.value;
        let agent = principal_for_token(&core, &value).unwrap().unwrap();
        assert_eq!(backlinks(&core, &agent, &setup), ["FAQ"]);

        // Nobody signed in to a Public Turtle reads no Personal Area.
        assert_eq!(backlinks(&core, &Principal::PublicReader, &setup), ["FAQ", "Minutes"]);
    }

    #[test]
    fn a_linking_page_behind_its_own_grants_is_listed_only_to_those_it_lets_read() {
        use crate::ops::grants::{break_inheritance, remove_grant, GrantHolder, InheritanceOf, RemoveGrant};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let engineering = area(&core, &grace, "Engineering");
        give_role(&core, &engineering, &ken, Role::Read);
        let setup = page(&core, &grace, &engineering, "Setup");
        let salaries = page(&core, &grace, &engineering, "Salaries");
        write(&core, &grace, &salaries, &format!("[x](turtle:{setup})"));
        assert_eq!(backlinks(&core, &ken, &setup), ["Salaries"]);

        // Its own Grants start as a copy of the Area's; Ken's is then taken away.
        break_inheritance(&core, &grace, InheritanceOf { entry_id: salaries.clone() }).unwrap();
        let ken_holder = GrantHolder::Member { member_id: "member-ken".into() };
        remove_grant(&core, &grace, RemoveGrant { area_id: engineering, entry_id: Some(salaries), holder: ken_holder }).unwrap();
        assert!(backlinks(&core, &ken, &setup).is_empty());
        assert_eq!(backlinks(&core, &grace, &setup), ["Salaries"]);
    }

    #[test]
    fn backlinks_of_a_page_the_caller_cannot_read_are_refused_like_a_missing_page() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let board = area(&core, &grace, "Board");
        let minutes = page(&core, &grace, &board, "Minutes");
        let ask = |page_id: &str| list_backlinks(&core, &ken, BacklinksOfPage { page_id: page_id.into() }).unwrap_err();

        let (hidden, missing) = (ask(&minutes), ask("no-such-page"));
        assert_eq!((hidden.kind(), hidden.message()), (missing.kind(), missing.message()));
        assert_eq!(hidden.kind(), "not_found");
    }
    #[test]
    fn links_written_by_restoring_a_version_are_found_like_any_other() {
        use crate::ops::versions::{restore_version, VersionOfPage};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        let faq = page(&core, &grace, &engineering, "FAQ");
        write(&core, &grace, &faq, &format!("[x](turtle:{setup})"));
        write(&core, &grace, &faq, "No link.");
        assert!(backlinks(&core, &grace, &setup).is_empty());

        restore_version(&core, &grace, VersionOfPage { page_id: faq, number: 1 }).unwrap();
        assert_eq!(backlinks(&core, &grace, &setup), ["FAQ"]);
    }

    #[test]
    fn an_index_left_by_an_older_turtle_shows_the_links_it_did_not_hold() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("turtle.db");
        let (grace, setup);
        {
            let core = Core::open(&db_path).unwrap();
            grace = member(&core, "Grace", false);
            let engineering = area(&core, &grace, "Engineering");
            setup = page(&core, &grace, &engineering, "Setup");
            let faq = page(&core, &grace, &engineering, "FAQ");
            write(&core, &grace, &faq, &format!("[x](turtle:{setup})"));
            core.save_changed_pages().unwrap();
            core.close_search().unwrap();
        }
        // The index as the Turtle before Backlinks left it: without links.
        let search = dir.path().join("search");
        std::fs::remove_dir_all(&search).unwrap();
        std::fs::create_dir_all(&search).unwrap();
        let mut schema = tantivy::schema::Schema::builder();
        schema.add_text_field("page_id", tantivy::schema::STRING | tantivy::schema::STORED);
        tantivy::Index::create_in_dir(&search, schema.build()).unwrap();
        std::fs::write(search.join("turtle-search-version"), "3").unwrap();
        std::fs::write(search.join("turtle-search-closed-cleanly"), "").unwrap();

        let core = Core::open(&db_path).unwrap();
        assert_eq!(backlinks(&core, &grace, &setup), ["FAQ"]);
    }

    /// The Backlinks of a Page as titles, one whose links are all in
    /// Comments with " (Comment)" behind it, once the index has caught up.
    fn marked_backlinks(core: &Core, reader: &Principal, page_id: &str) -> Vec<String> {
        core.save_changed_pages().unwrap();
        core.catch_up_search().unwrap();
        let listed = list_backlinks(core, reader, BacklinksOfPage { page_id: page_id.into() }).unwrap().output;
        let marked = |page: Backlink| if page.only_in_comments { format!("{} (Comment)", page.title) } else { page.title };
        listed.pages.into_iter().map(marked).collect()
    }

    fn comment(core: &Core, by: &Principal, page_id: &str, thread_id: Option<&str>, text: &str) -> crate::ops::comments::Thread {
        use crate::ops::comments::{add_comment, NewComment};
        let input = NewComment { page_id: page_id.into(), text: text.into(), thread_id: thread_id.map(String::from), ..NewComment::default() };
        add_comment(core, by, input).unwrap().output
    }

    #[test]
    fn a_page_link_in_a_comment_or_a_reply_makes_its_page_a_backlink_while_the_thread_is_open() {
        use crate::ops::comments::{delete_comment, reopen_thread, resolve_thread, CommentOfPage, ThreadOfPage};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        let laptops = page(&core, &grace, &engineering, "Laptops");
        let faq = page(&core, &grace, &engineering, "FAQ");
        let minutes = page(&core, &grace, &engineering, "Minutes");
        let of_thread = |page_id: &str, thread_id: &str| ThreadOfPage { page_id: page_id.into(), thread_id: thread_id.into() };

        let on_faq = comment(&core, &grace, &faq, None, &format!("Does [x](turtle:{setup}) cover this?"));
        let on_minutes = comment(&core, &grace, &minutes, None, "Which laptops?");
        let answer = comment(&core, &grace, &minutes, Some(&on_minutes.id), &format!("Those in [x](turtle:{laptops})."));
        assert_eq!(marked_backlinks(&core, &grace, &setup), ["FAQ (Comment)"]);
        assert_eq!(marked_backlinks(&core, &grace, &laptops), ["Minutes (Comment)"]);

        // A resolved Thread is out of the way, and its links with it.
        resolve_thread(&core, &grace, of_thread(&faq, &on_faq.id)).unwrap();
        assert!(marked_backlinks(&core, &grace, &setup).is_empty());
        reopen_thread(&core, &grace, of_thread(&faq, &on_faq.id)).unwrap();
        assert_eq!(marked_backlinks(&core, &grace, &setup), ["FAQ (Comment)"]);

        // A reply reopens its Thread, and with it the links of the Comments before.
        resolve_thread(&core, &grace, of_thread(&minutes, &on_minutes.id)).unwrap();
        assert!(marked_backlinks(&core, &grace, &laptops).is_empty());
        comment(&core, &grace, &minutes, Some(&on_minutes.id), "Thanks.");
        assert_eq!(marked_backlinks(&core, &grace, &laptops), ["Minutes (Comment)"]);

        // A deleted Comment never counts: a reply that is gone, and one that
        // leaves a line saying it was deleted for the replies after it.
        let reply_id = answer.comments[1].id.clone();
        delete_comment(&core, &grace, CommentOfPage { page_id: minutes.clone(), comment_id: reply_id }).unwrap();
        assert!(marked_backlinks(&core, &grace, &laptops).is_empty());
        comment(&core, &grace, &faq, Some(&on_faq.id), "It does.");
        let first_id = on_faq.comments[0].id.clone();
        delete_comment(&core, &grace, CommentOfPage { page_id: faq.clone(), comment_id: first_id }).unwrap();
        assert!(marked_backlinks(&core, &grace, &setup).is_empty());
    }

    #[test]
    fn editing_a_comment_moves_its_backlinks_to_the_pages_it_links_to_now() {
        use crate::ops::comments::{edit_comment, EditedComment};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        let laptops = page(&core, &grace, &engineering, "Laptops");
        let faq = page(&core, &grace, &engineering, "FAQ");
        let asked = comment(&core, &grace, &faq, None, &format!("Does [x](turtle:{setup}) cover this?"));
        assert_eq!(marked_backlinks(&core, &grace, &setup), ["FAQ (Comment)"]);
        let edit = |text: String| {
            let input = EditedComment { page_id: faq.clone(), comment_id: asked.comments[0].id.clone(), text };
            edit_comment(&core, &grace, input).unwrap();
        };

        edit(format!("Does [x](turtle:{laptops}) cover this?"));
        assert!(marked_backlinks(&core, &grace, &setup).is_empty());
        assert_eq!(marked_backlinks(&core, &grace, &laptops), ["FAQ (Comment)"]);

        edit("Does anything cover this?".into());
        assert!(marked_backlinks(&core, &grace, &laptops).is_empty());
    }

    #[test]
    fn a_page_linking_in_its_content_and_in_a_comment_is_listed_once_and_not_as_in_a_comment() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        let faq = page(&core, &grace, &engineering, "FAQ");
        let handbook = page(&core, &grace, &engineering, "Handbook");
        write(&core, &grace, &faq, &format!("See [x](turtle:{setup})."));
        comment(&core, &grace, &faq, None, &format!("And [x](turtle:{setup}) again, [twice](turtle:{setup})."));
        comment(&core, &grace, &handbook, None, &format!("Move this to [x](turtle:{setup})?"));
        // A Page's Comment that links to the Page itself lists nothing.
        comment(&core, &grace, &setup, None, &format!("[Here](turtle:{setup})"));

        assert_eq!(marked_backlinks(&core, &grace, &setup), ["FAQ", "Handbook (Comment)"]);

        // Once the content no longer links, the Comment still does.
        write(&core, &grace, &faq, "Nothing to see.");
        assert_eq!(marked_backlinks(&core, &grace, &setup), ["FAQ (Comment)", "Handbook (Comment)"]);
    }

    #[test]
    fn a_comment_on_a_page_the_reader_cannot_read_leaves_no_trace_in_the_backlinks() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let engineering = area(&core, &grace, "Engineering");
        let board = area(&core, &grace, "Board");
        give_role(&core, &engineering, &ken, Role::Read);
        let setup = page(&core, &grace, &engineering, "Setup");
        let faq = page(&core, &grace, &engineering, "FAQ");
        let minutes = page(&core, &grace, &board, "Minutes");
        for commented in [&faq, &minutes] {
            comment(&core, &grace, commented, None, &format!("[x](turtle:{setup})"));
        }

        assert_eq!(marked_backlinks(&core, &grace, &setup), ["FAQ (Comment)", "Minutes (Comment)"]);
        assert_eq!(marked_backlinks(&core, &ken, &setup), ["FAQ (Comment)"]);
        // Nobody signed in to a Public Turtle reads no Comments.
        assert!(marked_backlinks(&core, &Principal::PublicReader, &setup).is_empty());

        move_to_trash(&core, &grace, EntryId { id: faq }).unwrap();
        assert!(marked_backlinks(&core, &ken, &setup).is_empty());
    }

    #[test]
    fn search_does_not_find_a_page_by_the_words_of_its_comments() {
        use crate::ops::search::{search, SearchQuery};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        let faq = page(&core, &grace, &engineering, "FAQ");
        write(&core, &grace, &faq, "Questions about laptops.");
        comment(&core, &grace, &faq, None, &format!("Mention the zeppelin in [x](turtle:{setup})."));
        assert_eq!(marked_backlinks(&core, &grace, &setup), ["FAQ (Comment)"]);

        let found = |query: &str| -> Vec<String> {
            let input = SearchQuery { query: query.into(), area_id: None, limit: None };
            search(&core, &grace, input).unwrap().output.results.into_iter().map(|result| result.title).collect()
        };
        assert_eq!(found("laptops"), ["FAQ"]);
        assert!(found("zeppelin").is_empty());
    }

    #[test]
    fn an_index_left_by_a_turtle_before_comments_counted_shows_their_links() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("turtle.db");
        let (grace, setup);
        {
            let core = Core::open(&db_path).unwrap();
            grace = member(&core, "Grace", false);
            let engineering = area(&core, &grace, "Engineering");
            setup = page(&core, &grace, &engineering, "Setup");
            let faq = page(&core, &grace, &engineering, "FAQ");
            comment(&core, &grace, &faq, None, &format!("[x](turtle:{setup})"));
            core.save_changed_pages().unwrap();
            core.close_search().unwrap();
        }
        // The index as Turtle 0.6 before this left it, closed with nothing
        // pending: its Pages hold the links of their content only.
        let search = dir.path().join("search");
        std::fs::remove_dir_all(&search).unwrap();
        std::fs::create_dir_all(&search).unwrap();
        let mut schema = tantivy::schema::Schema::builder();
        schema.add_text_field("page_id", tantivy::schema::STRING | tantivy::schema::STORED);
        schema.add_text_field("links", tantivy::schema::STRING);
        tantivy::Index::create_in_dir(&search, schema.build()).unwrap();
        std::fs::write(search.join("turtle-search-version"), "4").unwrap();
        std::fs::write(search.join("turtle-search-closed-cleanly"), "").unwrap();

        let core = Core::open(&db_path).unwrap();
        assert_eq!(marked_backlinks(&core, &grace, &setup), ["FAQ (Comment)"]);
    }
}
