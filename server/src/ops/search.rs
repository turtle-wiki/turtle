//! Searching the Pages a principal can read, and keeping the search index
//! fed with what it needs to know about each Page.

use super::areas;
use super::attachments;
use super::permissions;
use super::tags;
use super::{Catalogue, Core, OpResult, Principal};
use crate::search::{Changes, Fragment, PageDocument, Pending};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "search",
        "Searches the titles, the content and the Attachment file names of the Pages the caller can read, in one Area or everywhere. Tolerates typos and English and German word forms, and ranks matches in a title first. Every word must match. The query also takes: tag:runbook or #runbook for Pages that carry a Tag; title:deploy for a word in the title only; \"an exact phrase\" for words next to each other as written, without typos or other word forms; area:Handbook or area:\"Team notes\" for an Area by its name; path:Runbooks or path:\"Engineering/Runbooks\" for the Pages beneath a Folder or Page by its title, after the titles above it; status:done for a Status in the content; by:Grace or by:me for who wrote the newest Version; updated:>2026-01-01, created:2025-06 or created:<2025 for when a Page was last changed or created, by UTC day, month or year; has:attachment, has:comment (an open Thread) and is:template; linksto:\"Release plan\" for the Pages that link to a Page of that title; -word, -tag:draft, -\"a phrase\" or NOT word to leave out what matches; a OR b for either of two. Without words or phrases to rank by, the Pages come in the order of their titles; with only exclusions nothing is found. What does not read as any of these is searched as plain words, never refused. Pages the caller cannot read never appear.",
        search,
    )
    .changes = false;
}

/// How many results a search returns when the caller names no limit.
const DEFAULT_LIMIT: u32 = 20;
/// The most results one search returns, whatever limit the caller names.
const MAX_LIMIT: u32 = 100;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchQuery {
    /// What to look for, as typed; every part must match. The last plain
    /// word also matches words it is the beginning of, so results can be
    /// shown while typing. Besides plain words:
    ///
    /// - `tag:runbook` or `#runbook`: the Page carries the Tag, whatever its
    ///   case; a Tag with spaces is written with hyphens or in quotes.
    /// - `title:deploy`, `title:"blue green"`: in the title only.
    /// - `"exact phrase"`: the words next to each other, in this order, as
    ///   written: no typos, no other word forms.
    /// - `area:Handbook`, `area:"Team notes"`: in an Area of that name,
    ///   whatever its case; an Area the caller cannot read matches nothing.
    /// - `path:Runbooks`, `path:"Engineering/Runbooks/Database"`: beneath a
    ///   Folder or Page of that title, or that Page itself, whatever its case.
    ///   Titles before it, each followed by `/`, are those right above it,
    ///   and the first may be its Area's name. Only what the caller can read
    ///   counts, so a Folder above that they cannot read is never matched.
    /// - `status:done`, `status:"on track"`: the content holds a Status with
    ///   that text, whatever its case.
    /// - `by:Grace`, `by:"Grace Hopper"`, `by:me`: the newest Version holds
    ///   changes of the person or Agent of that name, or one word of it,
    ///   whatever its case. Never matches for a caller without an account.
    /// - `updated:2026-01-31`, `created:2026-01`, `updated:2026`: last changed
    ///   (the newest Version, or when created if nobody has written in it) or
    ///   created on that day, in that month or in that year, in UTC; after
    ///   `>`, `>=`, `<` or `<=`, after, from, before or until it.
    /// - `has:attachment`; `has:comment`, an open Thread, which never matches
    ///   for a caller without an account; `is:template`.
    /// - `linksto:"Release plan"`: the content, or an open Thread, links to a
    ///   Page of that title the caller can read, whatever its case; only the
    ///   content for a caller without an account.
    /// - `-word`, `-tag:draft`, `-#draft`, `-"a phrase"`, `-title:x`, or
    ///   `NOT word`: leaves out the Pages that match it.
    /// - `a OR b`: either of the two; `OR` and `NOT` only in capitals.
    ///
    /// A field name is English and of any case. Whatever does not read as
    /// one of these, such as an unknown field, a value a field does not take
    /// (`has:foo`, `updated:yesterday`) or an unclosed quote, is searched as
    /// plain words; a query is never refused. A query of only
    /// exclusions finds nothing.
    pub query: String,
    /// The Area to search in; everything the caller can read if absent.
    #[serde(default)]
    pub area_id: Option<String>,
    /// The most results to return, from 1 to 100; 20 if absent. A number
    /// outside that range counts as the nearest one inside it.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchResults {
    /// The best match first, at most as many as the limit.
    pub results: Vec<SearchResult>,
    /// True when more Pages matched than the limit let through. A more
    /// specific query then finds what is missing.
    pub more: bool,
}

/// A Page that matched.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchResult {
    pub page_id: String,
    pub title: String,
    pub area_id: String,
    pub area_name: String,
    /// The titles of the Pages and Folders above the Page, from the top of
    /// its Area down.
    pub path: Vec<String>,
    /// A passage of the content around the first match, in pieces; the
    /// highlighted pieces are the words that matched. The file name of an
    /// Attachment when only that matched, the beginning of the content when
    /// only the title matched, and empty for a Page without content. A
    /// passage cut from a longer text begins or ends with "…".
    pub snippet: Vec<Fragment>,
}

pub fn search(core: &Core, principal: &Principal, input: SearchQuery) -> OpResult<SearchResults> {
    areas::reading(principal)?;
    let (readable, pages) = {
        let db = core.db();
        if let Some(area_id) = &input.area_id {
            areas::readable_area(&db, principal, area_id)?;
        }
        // Through a Share Link, the node it reads through also governs Pages
        // outside its root, which are left out by name.
        let pages = match permissions::shared_through(&db, principal)? {
            Some((root, _)) => Some(super::tree::pages_in_subtree(&db, &root)?),
            None => None,
        };
        (permissions::readable_through(&db, principal)?, pages)
    };
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize;
    let mut query = crate::search::query::parse(&input.query);
    for term in query.terms_mut() {
        if let crate::search::query::Term::Tag(tag) = term {
            *tag = tags::stored_form(tag);
        }
    }
    let areas = areas_by_name(core, principal, &query)?;
    let answered = super::search_terms::answer(&core.db(), principal, &query)?;
    // The index keeps out what the caller could not read when it last caught
    // up, which is what makes a search fast; the database has the last word
    // on each hit. When it drops some, the index is asked for more, so the
    // results are not cut short while readable Pages are left. One more than
    // is returned is how to know that there is more.
    let mut asked = limit + 1;
    // A wider round brings the hits of the one before again, which were
    // checked then and are not asked of the database twice.
    let mut checked = HashSet::new();
    let mut results = Vec::new();
    loop {
        let hits = core.search.search(&crate::search::Search {
            query: &query,
            areas: &areas,
            answered: &answered,
            area_id: input.area_id.as_deref(),
            readable: Some(&readable),
            pages: pages.as_deref(),
            limit: asked,
        })?;
        let exhausted = hits.len() < asked;
        let new = hits.into_iter().filter(|hit| checked.insert(hit.page_id.clone())).collect();
        add_readable(&core.db(), principal, input.area_id.as_deref(), new, limit + 1, &mut results)?;
        if results.len() > limit || exhausted {
            let more = results.len() > limit;
            results.truncate(limit);
            return Ok(SearchResults { results, more }.into());
        }
        asked *= 2;
    }
}

/// Adds the hits the principal may read at this moment to the results, in
/// the order given, until there are `limit` results. Hidden like any other
/// Page: also one removed, put in the Trash, closed to them or moved out of
/// the Area searched since it was indexed.
fn add_readable(
    db: &Connection,
    principal: &Principal,
    area_id: Option<&str>,
    hits: Vec<crate::search::Hit>,
    limit: usize,
    results: &mut Vec<SearchResult>,
) -> Result<(), super::OpError> {
    // The hits are mostly of a few Areas, each asked of the database once.
    let mut areas_read: HashMap<String, Option<areas::Area>> = HashMap::new();
    for hit in hits {
        if results.len() == limit {
            break;
        }
        let page = match super::tree::readable_entry(db, principal, &hit.page_id, Some(super::tree::Kind::Page)) {
            Ok(page) => page,
            Err(super::OpError::NotFound(_)) => continue,
            Err(error) => return Err(error),
        };
        if area_id.is_some_and(|area_id| area_id != page.area_id) {
            continue;
        }
        if !areas_read.contains_key(&page.area_id) {
            let area = match areas::readable_area(db, principal, &page.area_id) {
                Ok(area) => Some(area),
                Err(super::OpError::NotFound(_)) => None,
                Err(error) => return Err(error),
            };
            areas_read.insert(page.area_id.clone(), area);
        }
        let Some(area) = &areas_read[&page.area_id] else { continue };
        // Only the Folders and Pages above it that they can read are named.
        let path = super::tree::path_to(db, principal, &hit.page_id)?.into_iter().map(|entry| entry.title).collect();
        results.push(SearchResult {
            page_id: hit.page_id,
            title: page.title,
            area_id: area.id.clone(),
            area_name: area.name.clone(),
            path,
            snippet: hit.snippet,
        });
    }
    Ok(())
}

/// The IDs of the Areas the principal can read, by their names in lower
/// case, when the query names an Area; an Area they cannot read is not
/// there, so naming it finds nothing, just like a name no Area has.
fn areas_by_name(
    core: &Core,
    principal: &Principal,
    query: &crate::search::query::Query,
) -> Result<HashMap<String, Vec<String>>, super::OpError> {
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    if !query.terms().any(|term| matches!(term, crate::search::query::Term::Area(_))) {
        return Ok(by_name);
    }
    for area in areas::list_areas(core, principal, super::accounts::Nothing {})?.output.areas {
        by_name.entry(area.name.trim().to_lowercase()).or_default().push(area.id);
    }
    Ok(by_name)
}

/// How many Pages a rebuild of the index reads from the database at a
/// time: the database is free for operations in between, and only these
/// Pages' text is held, not that of all of them.
const REBUILD_BATCH: usize = 100;

/// The documents for what is pending, read from the database. When
/// everything is pending, they are read as the index takes them, a batch at
/// a time; a Page that changes meanwhile is pending again, so the next
/// catch-up brings it up to date.
pub(super) fn changes<'a>(core: &'a Core, pending: &Pending) -> anyhow::Result<Changes<'a>> {
    if pending.everything {
        // Every Page is in it, so the Pages pending on their own are too.
        let ids: Vec<String> = {
            let db = core.db();
            let mut statement = db.prepare("SELECT id FROM nodes WHERE kind = 'page' ORDER BY id")?;
            let ids = statement.query_map([], |row| row.get::<_, String>(0))?.collect::<Result<_, _>>()?;
            ids
        };
        let batches = ids.chunks(REBUILD_BATCH).map(<[String]>::to_vec).collect::<Vec<_>>();
        let documents = batches.into_iter().flat_map(move |batch| {
            let db = core.db();
            let read = batch.iter().map(|id| document(&db, id)).collect::<Vec<_>>();
            read.into_iter().filter_map(Result::transpose)
        });
        return Ok(Changes::Everything(Box::new(documents)));
    }
    let db = core.db();
    let mut pages = Vec::new();
    for id in &pending.pages {
        pages.push((id.clone(), document(&db, id)?));
    }
    Ok(Changes::Pages(pages))
}

/// A Page as the index needs it, or none when there is no such Page or it
/// is in the Trash.
fn document(db: &Connection, page_id: &str) -> anyhow::Result<Option<PageDocument>> {
    let found = db
        .query_row(
            "SELECT nodes.area_id, nodes.title, pages.state
             FROM nodes LEFT JOIN pages ON pages.id = nodes.id
             WHERE nodes.id = ?1 AND nodes.kind = 'page'",
            [page_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<Vec<u8>>>(2)?)),
        )
        .optional()?;
    let Some((area_id, title, state)) = found else { return Ok(None) };
    // A Page in the Trash is found by nobody until it is restored.
    if permissions::in_trash(db, page_id)? {
        return Ok(None);
    }
    let access = permissions::governing_node(db, page_id)?
        .ok_or_else(|| anyhow::anyhow!("Page {page_id} is in no Area"))?;
    let blocks = match state {
        Some(state) => crate::ydoc::read_state(&state)?,
        None => Vec::new(),
    };
    let text = crate::model::plain_text(&blocks);
    let links = crate::model::linked_pages(&blocks);
    let comment_links = super::comments::linked_pages(db, page_id)?;
    let statuses = crate::model::statuses(&blocks);
    let tags = tags::tags_of(db, page_id)?;
    let attachment_names = attachments::names_of(db, page_id)?;
    Ok(Some(PageDocument {
        page_id: page_id.to_string(),
        area_id,
        access,
        title,
        text,
        tags,
        attachment_names,
        statuses,
        links,
        comment_links,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::OpError;
    use crate::ops::areas::{create_area, Area, NewArea};
    use crate::ops::permissions::{Holder, Role};
    use crate::ops::testing::{fresh, give_role, member};
    use crate::ops::tags::{add_tag, remove_tag, PageTag};
    use crate::ops::tree::{create_folder, create_page, rename_page, NewEntry, RenameEntry};
    use crate::search::Fragment;

    fn area(core: &Core, admin: &Principal, name: &str) -> Area {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output
    }

    fn page(core: &Core, writer: &Principal, area: &Area, title: &str) -> String {
        let input = NewEntry { area_id: area.id.clone(), parent_id: None, title: title.into() };
        create_page(core, writer, input.into()).unwrap().output.id
    }

    /// Gives a Page content, as the editing server does when it saves one.
    fn write(core: &Core, page_id: &str, markdown: &str) {
        use yrs::{ReadTxn, StateVector, Transact};
        let doc = yrs::Doc::new();
        crate::ydoc::write(&doc, &crate::markdown::from_markdown(markdown));
        let state = doc.transact().encode_state_as_update_v1(&StateVector::default());
        core.db()
            .execute(
                "INSERT INTO pages (id, state) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET state = excluded.state",
                rusqlite::params![page_id, state],
            )
            .unwrap();
        core.page_changed(page_id);
    }

    /// The titles found, in order, once the index has caught up.
    fn found(core: &Core, principal: &Principal, query: &str) -> Vec<String> {
        core.catch_up_search().unwrap();
        let input = SearchQuery { query: query.into(), area_id: None, limit: None };
        let results = search(core, principal, input).unwrap().output.results;
        results.into_iter().map(|result| result.title).collect()
    }

    #[test]
    fn a_page_is_found_by_a_word_of_its_title() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        page(&core, &grace, &engineering, "Onboarding checklist");
        page(&core, &grace, &engineering, "Holidays");

        assert_eq!(found(&core, &grace, "onboarding"), ["Onboarding checklist"]);
    }

    #[test]
    fn a_page_is_found_by_a_word_of_its_content() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        page(&core, &grace, &engineering, "Holidays");

        write(&core, &setup, "# Laptop\n\nInstall **Docker** and the VPN client.\n");

        assert_eq!(found(&core, &grace, "docker"), ["Setup"]);
        assert_eq!(found(&core, &grace, "VPN laptop"), ["Setup"]);
        assert!(found(&core, &grace, "kubernetes").is_empty());
    }

    #[test]
    fn a_page_is_found_by_the_text_of_its_statuses() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let roadmap = page(&core, &grace, &engineering, "Roadmap");
        page(&core, &grace, &engineering, "Holidays");

        write(&core, &roadmap, "| Task | State |\n| - | - |\n| Build |:status[Blocked]{color=red}|\n");

        assert_eq!(found(&core, &grace, "blocked"), ["Roadmap"]);
        assert_eq!(found(&core, &grace, "build blocked"), ["Roadmap"]);
        assert!(found(&core, &grace, "red").is_empty());
    }

    #[test]
    fn a_query_with_a_typo_still_finds_the_page() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Onboarding checklist");
        write(&core, &setup, "Ask for a hardware token on the first day.\n");

        for query in ["onbaording", "onboardnig checklist", "hardwrae", "chekclist"] {
            assert_eq!(found(&core, &grace, query), ["Onboarding checklist"], "{query}");
        }
    }

    #[test]
    fn word_forms_match_in_english_and_german() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let release = page(&core, &grace, &engineering, "Release");
        let library = page(&core, &grace, &engineering, "Bibliothek");
        write(&core, &release, "We deployed the services on Friday.\n");
        write(&core, &library, "Jedes Buch steht im Regal.\n");

        // Too far apart to be typos, and neither begins the other.
        assert_eq!(found(&core, &grace, "deployment"), ["Release"]);
        assert_eq!(found(&core, &grace, "Bücher"), ["Bibliothek"]);
    }

    #[test]
    fn a_word_still_being_typed_finds_the_pages_it_begins() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Onboarding checklist");
        write(&core, &setup, "Ask for a hardware token on the first day.\n");
        page(&core, &grace, &engineering, "Holidays");

        for query in ["o", "onb", "checklist onbo", "hardw", "first da"] {
            assert_eq!(found(&core, &grace, query), ["Onboarding checklist"], "{query}");
        }
        // Only the last word is still being typed.
        assert!(found(&core, &grace, "onb checklist").is_empty());
    }

    #[test]
    fn a_match_in_a_title_ranks_above_a_match_in_the_text() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        write(&core, &setup, "Docker.\n\nDocker, docker and docker again: install Docker.\n");
        let notes = page(&core, &grace, &engineering, "Docker notes");
        write(&core, &notes, "A long page about something else entirely, mentioning containers once.\n");

        for query in ["docker", "dokcer", "dock"] {
            assert_eq!(found(&core, &grace, query), ["Docker notes", "Setup"], "{query}");
        }
    }

    #[test]
    fn pages_the_searcher_cannot_read_never_appear() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let secret = area(&core, &grace, "Secret project");
        let open = area(&core, &grace, "Handbook");
        let everyone = area(&core, &grace, "Announcements");
        let hidden = page(&core, &grace, &secret, "Roadmap 2027");
        write(&core, &hidden, "The roadmap nobody else may see.\n");
        page(&core, &grace, &open, "Roadmap overview");
        page(&core, &grace, &everyone, "Roadmap news");
        let linus = member(&core, "Linus", false);
        let ada = member(&core, "Ada", true);
        give_role(&core, &open.id, &linus, Role::Read);
        let root = crate::ops::tree::root_of(&core.db(), &everyone.id).unwrap();
        permissions::grant(&core.db(), &root, &Holder::AllMembers, Role::Read).unwrap();

        let seen = |principal| {
            let mut titles = found(&core, principal, "roadmap");
            titles.sort();
            titles
        };
        assert_eq!(seen(&grace), ["Roadmap 2027", "Roadmap news", "Roadmap overview"]);
        assert_eq!(seen(&ada), ["Roadmap 2027", "Roadmap news", "Roadmap overview"]);
        assert_eq!(seen(&linus), ["Roadmap news", "Roadmap overview"]);
        let outsider = member(&core, "Ken", false);
        assert_eq!(found(&core, &outsider, "nobody"), Vec::<String>::new());
        assert_eq!(seen(&outsider), ["Roadmap news"]);
    }

    /// A search for "runbook" among `pages` Pages that all match it, asking for at most `limit` results.
    fn runbooks(pages: usize, limit: Option<u32>) -> SearchResults {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        for number in 1..=pages {
            page(&core, &grace, &engineering, &format!("Runbook {number}"));
        }
        core.catch_up_search().unwrap();
        search(&core, &grace, SearchQuery { query: "runbook".into(), area_id: None, limit }).unwrap().output
    }

    #[test]
    fn a_search_without_a_limit_returns_twenty_results_and_says_when_more_matched() {
        let cut = runbooks(21, None);
        assert_eq!(cut.results.len(), 20);
        assert!(cut.more);

        let whole = runbooks(20, None);
        assert_eq!(whole.results.len(), 20);
        assert!(!whole.more);
    }

    #[test]
    fn a_search_returns_as_many_results_as_the_limit_allows() {
        let few = runbooks(8, Some(3));
        assert_eq!(few.results.len(), 3);
        assert!(few.more);

        let many = runbooks(25, Some(50));
        assert_eq!(many.results.len(), 25);
        assert!(!many.more);
    }

    #[test]
    fn a_limit_outside_one_to_a_hundred_counts_as_the_nearest_allowed() {
        let none = runbooks(2, Some(0));
        assert_eq!(none.results.len(), 1);
        assert!(none.more);

        let all = runbooks(101, Some(5000));
        assert_eq!(all.results.len(), 100);
        assert!(all.more);
    }

    #[test]
    fn pages_in_a_personal_area_are_found_by_its_member_alone() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let linus = member(&core, "Linus", false);
        let ada = member(&core, "Ada", true);
        let personal = crate::ops::testing::personal_area(&core, &grace);
        let personal = crate::ops::areas::get_area(&core, &grace, crate::ops::areas::AreaId { id: personal })
            .unwrap()
            .output;
        let note = page(&core, &grace, &personal, "Salary thoughts");
        write(&core, &note, "Ask for a raise in March.\n");
        let handbook = area(&core, &ada, "Handbook");
        page(&core, &ada, &handbook, "Salary bands");
        give_role(&core, &handbook.id, &grace, Role::Read);
        give_role(&core, &handbook.id, &linus, Role::Read);

        let seen = |principal| {
            let mut titles = found(&core, principal, "salary");
            titles.sort();
            titles
        };
        assert_eq!(seen(&grace), ["Salary bands", "Salary thoughts"]);
        assert_eq!(seen(&linus), ["Salary bands"]);
        assert_eq!(seen(&ada), ["Salary bands"]);
        assert!(found(&core, &ada, "raise").is_empty());

        // A Token limited to chosen Areas searches only those.
        let limited = crate::ops::tokens::NewToken {
            name: "Handbook only".into(),
            read_only: false,
            area_ids: Some(vec![handbook.id.clone()]),
            expires_at: None,
            agent_id: None,
        };
        let created = crate::ops::tokens::create_token(&core, &grace, limited).unwrap().output;
        let acting = crate::ops::tokens::principal_for_token(&core, &created.value).unwrap().unwrap();
        assert_eq!(seen(&acting), ["Salary bands"]);
    }

    #[test]
    fn nobody_signed_in_cannot_search() {
        let core = fresh();
        let input = SearchQuery { query: "roadmap".into(), area_id: None, limit: None };
        let refused = search(&core, &Principal::Anonymous, input).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
    }

    fn found_in(core: &Core, principal: &Principal, area: &str, query: &str) -> Result<Vec<String>, OpError> {
        core.catch_up_search().unwrap();
        let input = SearchQuery { query: query.into(), area_id: Some(area.into()), limit: None };
        let results = search(core, principal, input)?.output.results;
        Ok(results.into_iter().map(|result| result.title).collect())
    }

    #[test]
    fn a_search_in_an_area_finds_only_its_pages() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let sales = area(&core, &grace, "Sales");
        page(&core, &grace, &engineering, "Pricing engine");
        page(&core, &grace, &sales, "Pricing");

        assert_eq!(found_in(&core, &grace, &engineering.id, "pricing").unwrap(), ["Pricing engine"]);
        assert_eq!(found_in(&core, &grace, &sales.id, "pricing").unwrap(), ["Pricing"]);
        assert_eq!(found(&core, &grace, "pricing").len(), 2);
    }

    #[test]
    fn a_search_in_an_area_one_cannot_read_answers_like_one_that_does_not_exist() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let secret = area(&core, &grace, "Secret project");
        page(&core, &grace, &secret, "Roadmap");
        let linus = member(&core, "Linus", false);

        let hidden = found_in(&core, &linus, &secret.id, "roadmap").unwrap_err();
        let missing = found_in(&core, &linus, "no-such-area", "roadmap").unwrap_err();

        assert_eq!(hidden.kind(), "not_found");
        assert_eq!(hidden.message(), missing.message());
    }

    fn results(core: &Core, principal: &Principal, query: &str) -> Vec<SearchResult> {
        core.catch_up_search().unwrap();
        let input = SearchQuery { query: query.into(), area_id: None, limit: None };
        search(core, principal, input).unwrap().output.results
    }

    fn piece(text: &str, highlighted: bool) -> Fragment {
        Fragment { text: text.into(), highlighted }
    }

    fn highlighted(result: &SearchResult) -> Vec<&str> {
        result.snippet.iter().filter(|piece| piece.highlighted).map(|piece| piece.text.as_str()).collect()
    }

    #[test]
    fn a_result_shows_its_area_its_place_in_the_tree_and_the_match_in_context() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let guides = create_folder(
            &core,
            &grace,
            NewEntry { area_id: engineering.id.clone(), parent_id: None, title: "Guides".into() },
        )
        .unwrap()
        .output;
        let setup = create_page(
            &core,
            &grace,
            NewEntry { area_id: engineering.id.clone(), parent_id: Some(guides.id), title: "Setup".into() }.into(),
        )
        .unwrap()
        .output;
        let laptop = create_page(
            &core,
            &grace,
            NewEntry { area_id: engineering.id.clone(), parent_id: Some(setup.id), title: "Laptop".into() }.into(),
        )
        .unwrap()
        .output;
        write(&core, &laptop.id, "Every new colleague gets a laptop.\n\nInstall *Docker* before the first standup.\n");

        let found = results(&core, &grace, "docker");

        assert_eq!(found.len(), 1);
        let result = &found[0];
        assert_eq!(result.page_id, laptop.id);
        assert_eq!(result.title, "Laptop");
        assert_eq!(result.area_id, engineering.id);
        assert_eq!(result.area_name, "Engineering");
        assert_eq!(result.path, ["Guides", "Setup"]);
        assert_eq!(
            result.snippet,
            [
                piece("Every new colleague gets a laptop. Install ", false),
                piece("Docker", true),
                piece(" before the first standup.", false),
            ]
        );
    }

    #[test]
    fn a_snippet_highlights_typos_word_forms_and_words_being_typed_in_a_window_of_a_long_text() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let release = page(&core, &grace, &engineering, "Release");
        let filler = "lorem ipsum dolor sit amet ".repeat(20);
        write(&core, &release, &format!("{filler}We deployed Docker on Friday. {filler}\n"));

        for (query, expected) in [("dokcer", ["Docker"]), ("deployment", ["deployed"]), ("frid", ["Friday"])] {
            let found = results(&core, &grace, query);
            let snippet = &found[0].snippet;
            assert_eq!(highlighted(&found[0]), expected, "{query}");
            let text: String = snippet.iter().map(|piece| piece.text.as_str()).collect();
            assert!(text.starts_with('…') && text.ends_with('…'), "{query}: {text}");
            assert!(text.chars().count() < 300, "{query}: {text}");
        }
    }

    #[test]
    fn a_match_only_in_the_title_shows_the_beginning_of_the_text() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Docker");
        write(&core, &setup, "Install it first.\n");
        page(&core, &grace, &engineering, "Docker notes");

        let found = results(&core, &grace, "docker");

        let snippet = |title: &str| &found.iter().find(|result| result.title == title).unwrap().snippet;
        assert_eq!(snippet("Docker"), &[piece("Install it first.", false)]);
        assert!(snippet("Docker notes").is_empty());
    }

    #[test]
    fn a_renamed_or_rewritten_page_is_found_as_it_is_now() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let notes = page(&core, &grace, &engineering, "Notes");
        write(&core, &notes, "Discussed the budget.\n");
        assert_eq!(found(&core, &grace, "budget"), ["Notes"]);

        rename_page(&core, &grace, RenameEntry { id: notes.clone(), title: "Minutes".into() }).unwrap();
        write(&core, &notes, "Discussed the hiring plan.\n");

        assert_eq!(found(&core, &grace, "minutes"), ["Minutes"]);
        assert_eq!(found(&core, &grace, "hiring"), ["Minutes"]);
        assert!(found(&core, &grace, "notes").is_empty());
        assert!(found(&core, &grace, "budget").is_empty());
    }

    fn tag(core: &Core, writer: &Principal, page_id: &str, tag: &str) {
        let input = PageTag { page_id: page_id.into(), tag: tag.into() };
        add_tag(core, writer, input).unwrap();
    }

    #[test]
    fn a_tag_in_the_query_finds_the_pages_that_carry_it_whatever_the_case() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let rollback = page(&core, &grace, &engineering, "Rollback");
        let deploy = page(&core, &grace, &engineering, "Deploy");
        page(&core, &grace, &engineering, "Runbook ideas");
        tag(&core, &grace, &deploy, "Runbook");
        tag(&core, &grace, &rollback, "runbook");

        // A Tag alone lists its Pages by title.
        assert_eq!(found(&core, &grace, "#runbook"), ["Deploy", "Rollback"]);
        assert_eq!(found(&core, &grace, "#RunBook"), ["Deploy", "Rollback"]);
        assert!(found(&core, &grace, "#runbo").is_empty(), "a Tag is matched whole");
    }

    #[test]
    fn tags_combine_with_words_and_with_each_other_and_every_tag_must_be_present() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let deploy = page(&core, &grace, &engineering, "Deploy the API");
        let rollback = page(&core, &grace, &engineering, "Roll back the API");
        let dashboards = page(&core, &grace, &engineering, "Dashboards");
        write(&core, &dashboards, "Where the API metrics are.\n");
        tag(&core, &grace, &deploy, "runbook");
        tag(&core, &grace, &deploy, "production");
        tag(&core, &grace, &rollback, "runbook");
        tag(&core, &grace, &dashboards, "production");

        assert_eq!(found(&core, &grace, "api #runbook"), ["Deploy the API", "Roll back the API"]);
        assert_eq!(found(&core, &grace, "#production api"), ["Deploy the API", "Dashboards"]);
        assert_eq!(found(&core, &grace, "#runbook #Production"), ["Deploy the API"]);
        assert_eq!(found(&core, &grace, "#runbook roll"), ["Roll back the API"]);
        assert!(found(&core, &grace, "#runbook metrics").is_empty());
        assert!(found(&core, &grace, "#runbook #staging").is_empty());
    }

    #[test]
    fn a_tag_taken_off_a_page_no_longer_finds_it() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let deploy = page(&core, &grace, &engineering, "Deploy");
        tag(&core, &grace, &deploy, "runbook");
        assert_eq!(found(&core, &grace, "#runbook"), ["Deploy"]);

        let input = PageTag { page_id: deploy.clone(), tag: "Runbook".into() };
        remove_tag(&core, &grace, input).unwrap();

        assert!(found(&core, &grace, "#runbook").is_empty());
        assert_eq!(found(&core, &grace, "deploy"), ["Deploy"]);
    }

    #[test]
    fn a_tag_never_finds_a_page_the_searcher_cannot_read() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let engineering = area(&core, &grace, "Engineering");
        let finance = area(&core, &grace, "Finance");
        give_role(&core, &engineering.id, &ken, Role::Read);
        tag(&core, &grace, &page(&core, &grace, &engineering, "Deploy"), "runbook");
        tag(&core, &grace, &page(&core, &grace, &finance, "Payroll run"), "runbook");
        let personal = Area { id: crate::ops::testing::personal_area(&core, &grace), ..engineering.clone() };
        tag(&core, &grace, &page(&core, &grace, &personal, "My checklist"), "runbook");
        let ada = member(&core, "Ada", true);

        assert_eq!(found(&core, &ken, "#runbook"), ["Deploy"]);
        assert_eq!(found(&core, &ada, "#runbook"), ["Deploy", "Payroll run"]);
        assert_eq!(found(&core, &grace, "#runbook"), ["Deploy", "My checklist", "Payroll run"]);
    }

    #[test]
    fn an_agent_finds_pages_by_tag_within_its_roles() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let finance = area(&core, &grace, "Finance");
        tag(&core, &grace, &page(&core, &grace, &engineering, "Deploy"), "runbook");
        tag(&core, &grace, &page(&core, &grace, &finance, "Payroll run"), "runbook");
        let Principal::Member { id, .. } = &grace else { unreachable!() };
        let limits = crate::ops::TokenLimits { id: "t1".into(), read_only: true, areas: Some(vec![engineering.id.clone()]) };
        let acting_for_grace =
            Principal::Member { id: id.clone(), workspace_admin: false, session: None, token: Some(limits.clone()) };
        let reviewer = Principal::Agent { id: "agent-reviewer".into(), token: limits };
        core.db()
            .execute(
                "INSERT INTO agents (id, name, created_at) VALUES ('agent-reviewer', 'Reviewer', 0)",
                [],
            )
            .unwrap();
        let root = crate::ops::tree::root_of(&core.db(), &engineering.id).unwrap();
        permissions::grant(&core.db(), &root, &Holder::Agent("agent-reviewer".into()), Role::Read).unwrap();

        assert_eq!(found(&core, &acting_for_grace, "#runbook"), ["Deploy"]);
        assert_eq!(found(&core, &reviewer, "#runbook"), ["Deploy"]);
    }

    fn attach(core: &Core, writer: &Principal, page_id: &str, name: &str) -> String {
        use crate::ops::attachments::{attach_file, NewAttachment};
        // "hello" in base64.
        let input = NewAttachment { page_id: page_id.into(), name: name.into(), content: "aGVsbG8=".into() };
        attach_file(core, writer, input).unwrap().output.id
    }

    #[test]
    fn a_page_is_no_longer_found_by_the_file_name_of_an_attachment_removed_from_it() {
        use crate::ops::attachments::{remove_attachment, AttachmentId};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let finance = area(&core, &grace, "Finance");
        let planning = page(&core, &grace, &finance, "Planning");
        let budget = attach(&core, &grace, &planning, "Q3-budget.xlsx");
        attach(&core, &grace, &planning, "forecast.xlsx");
        assert_eq!(found(&core, &grace, "budget"), ["Planning"]);

        remove_attachment(&core, &grace, AttachmentId { id: budget }).unwrap();

        assert!(found(&core, &grace, "budget").is_empty());
        assert_eq!(found(&core, &grace, "forecast"), ["Planning"]);
    }

    #[test]
    fn a_page_is_found_by_the_file_name_of_its_attachment() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let finance = area(&core, &grace, "Finance");
        let planning = page(&core, &grace, &finance, "Planning");
        page(&core, &grace, &finance, "Holidays");
        core.catch_up_search().unwrap();

        attach(&core, &grace, &planning, "Q3-budget_final.xlsx");

        assert_eq!(found(&core, &grace, "budget"), ["Planning"]);
        assert_eq!(found(&core, &grace, "bugdet final"), ["Planning"]);
        assert_eq!(found(&core, &grace, "xlsx"), ["Planning"]);
    }

    #[test]
    fn a_match_only_in_a_file_name_shows_that_file_name_as_the_snippet() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let finance = area(&core, &grace, "Finance");
        let planning = page(&core, &grace, &finance, "Planning");
        write(&core, &planning, "Numbers for the quarter.\n");
        attach(&core, &grace, &planning, "notes.txt");
        attach(&core, &grace, &planning, "Q3-budget.xlsx");
        let review = page(&core, &grace, &finance, "Review");
        write(&core, &review, "The budget was met.\n");
        attach(&core, &grace, &review, "budget.pdf");

        let hits = results(&core, &grace, "budget");

        let snippet = |title: &str| &hits.iter().find(|result| result.title == title).unwrap().snippet;
        assert_eq!(snippet("Planning"), &[piece("Q3-", false), piece("budget", true), piece(".xlsx", false)]);
        // A match in the text is shown before one in a file name.
        assert_eq!(
            snippet("Review"),
            &[piece("The ", false), piece("budget", true), piece(" was met.", false)]
        );
    }

    #[test]
    fn a_page_just_put_in_the_trash_is_not_found_before_the_index_catches_up() {
        use crate::ops::trash::{move_to_trash, EntryId};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let finance = area(&core, &grace, "Finance");
        let budget = page(&core, &grace, &finance, "Budget");
        assert_eq!(found(&core, &grace, "budget"), ["Budget"]);

        move_to_trash(&core, &grace, EntryId { id: budget }).unwrap();

        let input = SearchQuery { query: "budget".into(), area_id: None, limit: None };
        assert!(search(&core, &grace, input).unwrap().output.results.is_empty());
    }

    fn folder(core: &Core, writer: &Principal, area: &Area, title: &str) -> String {
        let input = NewEntry { area_id: area.id.clone(), parent_id: None, title: title.into() };
        create_folder(core, writer, input).unwrap().output.id
    }

    fn page_in(core: &Core, writer: &Principal, area: &Area, folder: &str, title: &str) -> String {
        let input = NewEntry { area_id: area.id.clone(), parent_id: Some(folder.into()), title: title.into() };
        create_page(core, writer, input.into()).unwrap().output.id
    }

    /// Gives a Folder Grants of its own and takes the Member's away there.
    fn close_to(core: &Core, admin: &Principal, area: &Area, folder: &str, member: &Principal) {
        use crate::ops::grants::{break_inheritance, remove_grant, GrantHolder, InheritanceOf, RemoveGrant};
        let Principal::Member { id, .. } = member else { panic!("only a Member is shut out") };
        break_inheritance(core, admin, InheritanceOf { entry_id: folder.into() }).unwrap();
        let holder = GrantHolder::Member { member_id: id.clone() };
        remove_grant(core, admin, RemoveGrant { area_id: area.id.clone(), entry_id: Some(folder.into()), holder }).unwrap();
    }

    /// What a search finds as the index is, without letting it catch up.
    fn found_now(core: &Core, principal: &Principal, query: &str, area_id: Option<&str>, limit: Option<u32>) -> (Vec<String>, bool) {
        let input = SearchQuery { query: query.into(), area_id: area_id.map(String::from), limit };
        let found = search(core, principal, input).unwrap().output;
        (found.results.into_iter().map(|result| result.title).collect(), found.more)
    }

    #[test]
    fn a_page_closed_to_a_member_is_not_found_before_the_index_catches_up() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let linus = member(&core, "Linus", false);
        let handbook = area(&core, &grace, "Handbook");
        give_role(&core, &handbook.id, &linus, Role::Read);
        let hr = folder(&core, &grace, &handbook, "HR");
        let salaries = page_in(&core, &grace, &handbook, &hr, "Salaries");
        write(&core, &salaries, "Pay rises in May.\n");
        tag(&core, &grace, &salaries, "payroll");
        assert_eq!(found(&core, &linus, "salaries"), ["Salaries"]);

        close_to(&core, &grace, &handbook, &hr, &linus);

        for query in ["salaries", "pay rises", "#payroll"] {
            assert_eq!(found_now(&core, &linus, query, None, None), (vec![], false), "{query}");
            assert_eq!(found_now(&core, &linus, query, Some(&handbook.id), None), (vec![], false), "{query}");
        }
        assert_eq!(found_now(&core, &grace, "salaries", None, None).0, ["Salaries"]);
    }

    #[test]
    fn a_page_a_share_link_no_longer_shows_is_not_found_before_the_index_catches_up() {
        use crate::ops::grants::{break_inheritance, InheritanceOf};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let handbook = area(&core, &grace, "Handbook");
        let guides = folder(&core, &grace, &handbook, "Guides");
        page_in(&core, &grace, &handbook, &guides, "Install");
        let hr = create_folder(&core, &grace, NewEntry { area_id: handbook.id.clone(), parent_id: Some(guides.clone()), title: "HR".into() })
            .unwrap()
            .output
            .id;
        let salaries = page_in(&core, &grace, &handbook, &hr, "Salaries");
        write(&core, &salaries, "Pay rises in May.\n");
        let link = Principal::ShareReader { link_id: "link".into(), root_id: guides };
        assert_eq!(found(&core, &link, "salaries"), ["Salaries"]);

        break_inheritance(&core, &grace, InheritanceOf { entry_id: hr }).unwrap();

        assert_eq!(found_now(&core, &link, "salaries", None, None), (vec![], false));
        assert_eq!(found_now(&core, &link, "pay rises", None, None), (vec![], false));
        assert_eq!(found_now(&core, &link, "install", None, None).0, ["Install"]);
    }

    #[test]
    fn pages_closed_since_they_were_indexed_neither_cut_the_results_short_nor_count_as_more() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let linus = member(&core, "Linus", false);
        let engineering = area(&core, &grace, "Engineering");
        give_role(&core, &engineering.id, &linus, Role::Read);
        let private = folder(&core, &grace, &engineering, "Private");
        // Titles of one length, so none ranks above another by its length.
        for number in 10..15 {
            tag(&core, &grace, &page_in(&core, &grace, &engineering, &private, &format!("Runbook {number}")), "ops");
        }
        for number in 15..35 {
            tag(&core, &grace, &page(&core, &grace, &engineering, &format!("Runbook {number}")), "ops");
        }
        core.catch_up_search().unwrap();

        close_to(&core, &grace, &engineering, &private, &linus);

        let open: Vec<String> = (15..35).map(|number| format!("Runbook {number}")).collect();
        let (mut titles, more) = found_now(&core, &linus, "runbook", None, None);
        titles.sort();
        assert_eq!((titles, more), (open.clone(), false));
        let (titles, more) = found_now(&core, &linus, "runbook", None, Some(19));
        assert_eq!(titles.len(), 19);
        assert!(titles.iter().all(|title| open.contains(title)), "{titles:?}");
        assert!(more);
        // In the order of their titles, the closed ones come first.
        let first = vec!["Runbook 15".to_string(), "Runbook 16".into(), "Runbook 17".into()];
        assert_eq!(found_now(&core, &linus, "#ops", None, Some(3)), (first, true));
        assert_eq!(found_now(&core, &linus, "#ops", None, Some(20)), (open, false));
    }

    #[test]
    fn a_page_moved_to_another_area_is_not_found_in_the_one_it_left_before_the_index_catches_up() {
        use crate::ops::moves::{move_entry, MoveEntry, Place};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let sales = area(&core, &grace, "Sales");
        let pricing = page(&core, &grace, &engineering, "Pricing");
        assert_eq!(found_in(&core, &grace, &engineering.id, "pricing").unwrap(), ["Pricing"]);

        let to = Place { area_id: sales.id.clone(), parent_id: None, before_id: None };
        move_entry(&core, &grace, MoveEntry { id: pricing, to }).unwrap();

        assert_eq!(found_now(&core, &grace, "pricing", Some(&engineering.id), None), (vec![], false));
    }

    #[test]
    fn grants_changed_just_before_turtle_was_killed_hold_in_the_index_after_a_restart() {
        use crate::ops::grants::{restore_inheritance, InheritanceOf};
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("turtle.db");
        let (linus, hr);
        {
            let core = Core::open(&db_path).unwrap();
            let grace = member(&core, "Grace", false);
            linus = member(&core, "Linus", false);
            let handbook = area(&core, &grace, "Handbook");
            give_role(&core, &handbook.id, &linus, Role::Read);
            hr = folder(&core, &grace, &handbook, "HR");
            page_in(&core, &grace, &handbook, &hr, "Salaries");
            close_to(&core, &grace, &handbook, &hr, &linus);
            assert!(found(&core, &linus, "salaries").is_empty());
            // The index would only ever keep a Page from someone newly let
            // in: the database refuses whoever was shut out.
            restore_inheritance(&core, &grace, InheritanceOf { entry_id: hr.clone() }).unwrap();
            // Dropped without catching up or closing, as when the process is killed.
        }

        let core = Core::open(&db_path).unwrap();

        assert_eq!(found(&core, &linus, "salaries"), ["Salaries"]);
    }

    #[test]
    fn a_missing_index_is_rebuilt_from_the_database_on_start() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("turtle.db");
        let grace;
        {
            let core = Core::open(&db_path).unwrap();
            grace = member(&core, "Grace", false);
            let engineering = area(&core, &grace, "Engineering");
            let setup = page(&core, &grace, &engineering, "Setup");
            write(&core, &setup, "Install Docker.\n");
            core.catch_up_search().unwrap();
        }
        std::fs::remove_dir_all(dir.path().join("search")).unwrap();

        let core = Core::open(&db_path).unwrap();

        assert_eq!(found(&core, &grace, "docker"), ["Setup"]);
    }

    #[test]
    fn a_rebuilt_index_holds_every_page_however_many_there_are() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("turtle.db");
        let grace;
        let pages = 2 * REBUILD_BATCH + REBUILD_BATCH / 2;
        {
            let core = Core::open(&db_path).unwrap();
            grace = member(&core, "Grace", false);
            let engineering = area(&core, &grace, "Engineering");
            for n in 0..pages {
                let id = page(&core, &grace, &engineering, &format!("Note {n}"));
                write(&core, &id, &format!("Ticket ticket{n}x.\n"));
            }
        }
        std::fs::remove_dir_all(dir.path().join("search")).unwrap();

        let core = Core::open(&db_path).unwrap();

        for n in 0..pages {
            assert!(found(&core, &grace, &format!("\"ticket{n}x\"")).contains(&format!("Note {n}")), "Note {n} is not found");
        }
    }

    #[test]
    fn changes_not_yet_indexed_when_turtle_stopped_are_found_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("turtle.db");
        let grace;
        {
            let core = Core::open(&db_path).unwrap();
            grace = member(&core, "Grace", false);
            let engineering = area(&core, &grace, "Engineering");
            core.catch_up_search().unwrap();
            page(&core, &grace, &engineering, "Budget");
            core.close_search().unwrap();
        }
        {
            let core = Core::open(&db_path).unwrap();
            assert_eq!(found(&core, &grace, "budget"), ["Budget"]);
            let engineering = area(&core, &grace, "Sales");
            page(&core, &grace, &engineering, "Pricing");
            // Dropped without closing, as when the process is killed.
        }

        let core = Core::open(&db_path).unwrap();

        assert_eq!(found(&core, &grace, "budget"), ["Budget"]);
        assert_eq!(found(&core, &grace, "pricing"), ["Pricing"]);
    }

    /// The titles found, in the order of the alphabet.
    fn found_sorted(core: &Core, principal: &Principal, query: &str) -> Vec<String> {
        let mut titles = found(core, principal, query);
        titles.sort();
        titles
    }

    #[test]
    fn a_tag_field_finds_the_pages_that_carry_the_tag_like_a_hash() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let deploy = page(&core, &grace, &engineering, "Deploy");
        let pager = page(&core, &grace, &engineering, "Pager");
        page(&core, &grace, &engineering, "Runbook ideas");
        tag(&core, &grace, &deploy, "Runbook");
        tag(&core, &grace, &pager, "on call");

        assert_eq!(found(&core, &grace, "tag:runbook"), ["Deploy"]);
        assert_eq!(found(&core, &grace, "Tag:RUNBOOK"), ["Deploy"]);
        assert_eq!(found(&core, &grace, r#"tag:"on call""#), ["Pager"]);
        assert_eq!(found(&core, &grace, "tag:on-call"), ["Pager"]);
    }

    #[test]
    fn a_title_field_finds_words_in_the_title_only() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        page(&core, &grace, &engineering, "Deploy checklist");
        let notes = page(&core, &grace, &engineering, "Notes");
        write(&core, &notes, "How we deploy on Fridays.\n");
        let colours = page(&core, &grace, &engineering, "Blue green rollout");
        write(&core, &colours, "Green blue.\n");
        page(&core, &grace, &engineering, "Green and blue");

        assert_eq!(found(&core, &grace, "title:deploy"), ["Deploy checklist"]);
        // Typos and word forms still count in a title, but not a word still being typed.
        assert_eq!(found(&core, &grace, "title:deplyo"), ["Deploy checklist"]);
        assert_eq!(found(&core, &grace, "title:deployed"), ["Deploy checklist"]);
        assert!(found(&core, &grace, "title:depl").is_empty());
        assert_eq!(found(&core, &grace, r#"title:"blue green""#), ["Blue green rollout"]);
    }

    #[test]
    fn an_exact_phrase_finds_its_words_next_to_each_other_in_order_as_written() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let exact = page(&core, &grace, &engineering, "Release");
        write(&core, &exact, "We do blue green deployments.\n");
        let reversed = page(&core, &grace, &engineering, "Palette");
        write(&core, &reversed, "Green blue and red.\n");
        let apart = page(&core, &grace, &engineering, "Garden");
        write(&core, &apart, "Blue sky over green grass.\n");
        let forms = page(&core, &grace, &engineering, "History");
        write(&core, &forms, "We deployed the services.\n");

        assert_eq!(found(&core, &grace, r#""blue green""#), ["Release"]);
        assert_eq!(found(&core, &grace, r#""Blue Green""#), ["Release"]);
        assert_eq!(found(&core, &grace, r#""deployed the services""#), ["History"]);
        // Neither typos nor word forms nor beginnings of words.
        assert!(found(&core, &grace, r#""blue gren""#).is_empty());
        assert!(found(&core, &grace, r#""deploy the services""#).is_empty());
        assert!(found(&core, &grace, r#""blue gree""#).is_empty());
        // Curly quotes, as autocorrection types them, work alike.
        assert_eq!(found(&core, &grace, "„blue green“"), ["Release"]);
    }

    #[test]
    fn an_exact_phrase_is_highlighted_only_where_it_stands_whole() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let release = page(&core, &grace, &engineering, "Release");
        write(&core, &release, "Green is fine. We do blue green deployments.\n");

        let found = results(&core, &grace, r#""blue green""#);

        assert_eq!(highlighted(&found[0]), ["blue green"]);
    }

    #[test]
    fn an_excluded_term_leaves_out_the_pages_that_match_it() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let final_plan = page(&core, &grace, &engineering, "Deploy plan");
        write(&core, &final_plan, "How we deploy.\n");
        let draft = page(&core, &grace, &engineering, "Deploy draft");
        write(&core, &draft, "How we might deploy.\n");
        tag(&core, &grace, &draft, "draft");
        let legacy = page(&core, &grace, &engineering, "Deploy legacy");
        write(&core, &legacy, "How we used to deploy with blue green switches.\n");

        assert_eq!(found_sorted(&core, &grace, "deploy -draft"), ["Deploy legacy", "Deploy plan"]);
        assert_eq!(found_sorted(&core, &grace, "deploy -tag:draft"), ["Deploy legacy", "Deploy plan"]);
        assert_eq!(found_sorted(&core, &grace, "deploy -#draft"), ["Deploy legacy", "Deploy plan"]);
        assert_eq!(found_sorted(&core, &grace, r#"deploy -"blue green""#), ["Deploy draft", "Deploy plan"]);
        assert_eq!(found_sorted(&core, &grace, "deploy -title:legacy"), ["Deploy draft", "Deploy plan"]);
        assert_eq!(found_sorted(&core, &grace, "deploy NOT legacy"), ["Deploy draft", "Deploy plan"]);
        assert_eq!(found(&core, &grace, "deploy -draft -legacy"), ["Deploy plan"]);
        // A word form is left out too, but not a word a typo away.
        assert_eq!(found_sorted(&core, &grace, "deploy -drafts"), ["Deploy legacy", "Deploy plan"]);
        assert_eq!(found(&core, &grace, "deploy -pln").len(), 3);
    }

    #[test]
    fn a_query_of_only_exclusions_finds_nothing() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        page(&core, &grace, &engineering, "Deploy plan");

        for query in ["-draft", "-tag:draft", "NOT draft", r#"-"a phrase""#] {
            assert!(found(&core, &grace, query).is_empty(), "{query}");
        }
    }

    #[test]
    fn a_snippet_highlights_neither_excluded_words_nor_field_names() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let plan = page(&core, &grace, &engineering, "Plan");
        write(&core, &plan, "The deploy plan names a title and a tag for every release.\n");

        let found = results(&core, &grace, "deploy -draft title:plan tag:x OR release");

        assert_eq!(highlighted(&found[0]), ["deploy", "release"]);
    }

    #[test]
    fn or_finds_the_pages_that_match_either_side() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let kafka = page(&core, &grace, &engineering, "Queues");
        write(&core, &kafka, "We run Kafka.\n");
        page(&core, &grace, &engineering, "RabbitMQ setup");
        let howto = page(&core, &grace, &engineering, "Rollback");
        tag(&core, &grace, &howto, "howto");
        page(&core, &grace, &engineering, "Holidays");

        assert_eq!(found_sorted(&core, &grace, "kafka OR rabbitmq"), ["Queues", "RabbitMQ setup"]);
        assert_eq!(found_sorted(&core, &grace, "kafka OR rabbitmq OR #howto"), ["Queues", "RabbitMQ setup", "Rollback"]);
        // Everything else is still required.
        assert_eq!(found(&core, &grace, "setup kafka OR rabbitmq"), ["RabbitMQ setup"]);
        // A lower-case or is a word.
        assert!(found(&core, &grace, "kafka or rabbitmq").is_empty());
    }

    #[test]
    fn an_area_field_limits_to_the_areas_of_that_name_whatever_the_case() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let handbook = area(&core, &grace, "Handbook");
        let notes = area(&core, &grace, "Team notes");
        page(&core, &grace, &handbook, "Budget rules");
        page(&core, &grace, &notes, "Budget meeting");

        assert_eq!(found(&core, &grace, "budget area:handbook"), ["Budget rules"]);
        assert_eq!(found(&core, &grace, r#"area:"team NOTES" budget"#), ["Budget meeting"]);
        assert_eq!(found(&core, &grace, "budget -area:Handbook"), ["Budget meeting"]);
        // With nothing else, its Pages in the order of their titles.
        assert_eq!(found(&core, &grace, "area:Handbook"), ["Budget rules"]);
        // Together with the Area switch it narrows further.
        assert!(found_in(&core, &grace, &notes.id, "budget area:handbook").unwrap().is_empty());
        assert_eq!(found_in(&core, &grace, &handbook.id, "budget area:handbook").unwrap(), ["Budget rules"]);
    }

    #[test]
    fn an_area_field_naming_an_area_one_cannot_read_finds_what_a_name_no_area_has_finds() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let secret = area(&core, &grace, "Secret project");
        let open = area(&core, &grace, "Handbook");
        page(&core, &grace, &secret, "Budget 2027");
        page(&core, &grace, &open, "Budget rules");
        let linus = member(&core, "Linus", false);
        give_role(&core, &open.id, &linus, Role::Read);

        assert!(found(&core, &linus, r#"budget area:"Secret project""#).is_empty());
        assert!(found(&core, &linus, r#"budget area:"No such area""#).is_empty());
        assert_eq!(found(&core, &linus, r#"budget -area:"Secret project""#), ["Budget rules"]);
        assert_eq!(found(&core, &grace, r#"budget area:"Secret project""#), ["Budget 2027"]);
    }

    #[test]
    fn a_query_that_does_not_read_as_fields_is_searched_as_plain_words_and_never_refused() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &engineering, "Setup");
        write(&core, &setup, "Set the foo option to bar, then deploy blue green.\n");

        assert_eq!(found(&core, &grace, "foo:bar"), ["Setup"]);
        assert_eq!(found(&core, &grace, r#"deploy "blue gre"#), ["Setup"]);
        assert_eq!(found(&core, &grace, "deploy -"), ["Setup"]);
        for query in ["title:", "OR", "NOT", "-", r#"""#, r#"title:"""#, "a OR", "NOT OR -", "tag:", "#", "area:", "path:/", "has:foo", "is:", "updated:>", "by:", r#"linksto:"""#, "status: x"] {
            core.catch_up_search().unwrap();
            let input = SearchQuery { query: query.into(), area_id: None, limit: None };
            assert!(search(&core, &grace, input).is_ok(), "{query}");
        }
    }
}
