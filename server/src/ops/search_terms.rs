//! What the database answers for the terms of a search query that the index
//! does not know, such as `path:` or `by:`: the Pages each matches, read
//! when the query is asked, so none of it can be out of date in the index.
//! The Pages answered need not all be readable: the index keeps to what the
//! caller can read, and each hit is checked again. What a term names, a
//! Folder above or a Page linked to, is looked for only among what the
//! caller can read, so a query never confirms what they cannot.

use super::comments;
use super::tree::{self, Kind};
use super::{OpError, Principal};
use crate::search::query::{Period, Query, Term};
use crate::search::Answer;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};

/// The answer for each term of the query that the database answers.
pub(super) fn answer(db: &Connection, principal: &Principal, query: &Query) -> Result<HashMap<Term, Answer>, OpError> {
    let mut answered = HashMap::new();
    for term in query.terms() {
        if answered.contains_key(term) {
            continue;
        }
        let answer = match term {
            Term::Path(path) => Answer::Pages(in_path(db, principal, path)?),
            Term::EditedBy(name) => Answer::Pages(edited_by(db, principal, name)?),
            Term::Updated(period) => Answer::Pages(updated(db, period)?),
            Term::Created(period) => Answer::Pages(pages(
                db,
                "SELECT id FROM nodes WHERE kind = 'page' AND (?1 IS NULL OR created_at >= ?1) AND (?2 IS NULL OR created_at < ?2)",
                period,
            )?),
            Term::HasAttachment => Answer::Pages(pages(db, "SELECT DISTINCT page_id FROM attachments", &Period::default())?),
            // Nobody without an account reads Comments, nor learns there are any.
            Term::HasComment if !comments::readable_by(principal) => Answer::Pages(Vec::new()),
            Term::HasComment => Answer::Pages(pages(
                db,
                "SELECT DISTINCT comment_threads.page_id FROM comment_threads
                 WHERE comment_threads.resolved_at IS NULL
                   AND EXISTS (SELECT 1 FROM comments WHERE comments.thread_id = comment_threads.id AND comments.deleted_at IS NULL)",
                &Period::default(),
            )?),
            Term::Template => Answer::Pages(pages(db, "SELECT id FROM nodes WHERE template IS NOT NULL", &Period::default())?),
            Term::LinksTo(title) => Answer::LinkingTo {
                pages: titled(db, principal, title)?,
                in_comments: comments::readable_by(principal),
            },
            Term::Words { .. } | Term::Phrase { .. } | Term::Tag(_) | Term::Area(_) | Term::Status(_) => continue,
        };
        answered.insert(term.clone(), answer);
    }
    Ok(answered)
}

/// The Pages a query gives, which takes a period's two ends as `?1` and
/// `?2`, though it need not use them.
fn pages(db: &Connection, sql: &str, period: &Period) -> rusqlite::Result<Vec<String>> {
    let mut statement = db.prepare(sql)?;
    let bound = statement.parameter_count();
    match bound {
        0 => statement.query_map([], |row| row.get(0))?.collect(),
        _ => statement.query_map(rusqlite::params![period.from, period.until], |row| row.get(0))?.collect(),
    }
}

/// A name or title as it is compared: in lower case, its words one space
/// apart.
fn folded(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The Pages last changed in the period: when their newest Version was
/// recorded, as a Page shows it, or when it was created if nobody has
/// written in it yet.
fn updated(db: &Connection, period: &Period) -> rusqlite::Result<Vec<String>> {
    pages(
        db,
        "SELECT nodes.id FROM nodes
         LEFT JOIN (SELECT versions.page_id, versions.recorded_at AS at FROM versions
                    JOIN (SELECT page_id, MAX(number) AS number FROM versions GROUP BY page_id) AS last
                      ON last.page_id = versions.page_id AND last.number = versions.number) AS newest
           ON newest.page_id = nodes.id
         WHERE nodes.kind = 'page'
           AND (?1 IS NULL OR coalesce(newest.at, nodes.created_at) >= ?1)
           AND (?2 IS NULL OR coalesce(newest.at, nodes.created_at) < ?2)",
        period,
    )
}

/// Whether a name is the one asked for, whatever its case: the whole of it
/// or one word of it.
fn is_named(name: &str, asked: &str) -> bool {
    let (name, asked) = (folded(name), folded(asked));
    !asked.is_empty() && (name == asked || name.split(' ').any(|word| word == asked))
}

/// The Pages whose newest Version holds changes of the person or Agent of
/// that name, or of the caller for `me`. Nobody signed in learns who wrote
/// a Page (ADR-0015), so for them it is none.
fn edited_by(db: &Connection, principal: &Principal, name: &str) -> rusqlite::Result<Vec<String>> {
    if principal.is_anonymous() {
        return Ok(Vec::new());
    }
    let me = name.trim().eq_ignore_ascii_case("me");
    let mut statement = db.prepare(
        "SELECT version_authors.page_id, version_authors.member_id, members.name, version_authors.agent, version_authors.agent_id, agents.name
         FROM version_authors
         JOIN (SELECT page_id, MAX(number) AS number FROM versions GROUP BY page_id) AS newest
           ON newest.page_id = version_authors.page_id AND newest.number = version_authors.number
         LEFT JOIN members ON members.id = version_authors.member_id
         LEFT JOIN agents ON agents.id = version_authors.agent_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
        ))
    })?;
    let mut pages = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        // An Agent acting through a Member's Token is named in `agent`, and
        // the Page shows it beside the Member, so either name finds it.
        let (page_id, member_id, member_name, acting_agent, agent_id, agent_name) = row?;
        let matches = if me {
            match principal {
                Principal::Member { id, .. } => member_id.as_deref() == Some(id.as_str()),
                Principal::Agent { id, .. } => agent_id.as_deref() == Some(id.as_str()),
                _ => false,
            }
        } else {
            (!acting_agent.is_empty() && is_named(&acting_agent, name))
                || member_name.or(agent_name).is_some_and(|author| is_named(&author, name))
        };
        if matches && seen.insert(page_id.clone()) {
            pages.push(page_id);
        }
    }
    Ok(pages)
}

/// The Pages of that title, whatever its case, that the caller can read.
fn titled(db: &Connection, principal: &Principal, title: &str) -> Result<Vec<String>, OpError> {
    let mut found = Vec::new();
    for (id, _) in entries_titled(db, title, "AND kind = 'page'")? {
        match tree::readable_entry(db, principal, &id, Some(Kind::Page)) {
            Ok(_) => found.push(id),
            Err(OpError::NotFound(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(found)
}

/// The Folders and Pages of that title, whatever its case, among those that
/// also `filter` in SQL, with their Areas.
fn entries_titled(db: &Connection, title: &str, filter: &str) -> rusqlite::Result<Vec<(String, String)>> {
    let title = folded(title);
    if title.is_empty() {
        return Ok(Vec::new());
    }
    // SQLite folds the case of ASCII letters only; Rust folds the rest.
    let mut statement = db.prepare(&format!("SELECT id, area_id, title FROM nodes WHERE kind IN ('page', 'folder') {filter}"))?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?;
    let mut found = Vec::new();
    for row in rows {
        let (id, area_id, entry_title) = row?;
        if folded(&entry_title) == title {
            found.push((id, area_id));
        }
    }
    Ok(found)
}

/// The Pages in the Subtree of each Folder or Page the path names: by its
/// title last, after as many of the titles above it as are written, each
/// followed by `/`, which may begin with the name of its Area. Only the
/// titles of what the caller can read count, both of the Entry and of those
/// above it, as its path shows them to the caller.
fn in_path(db: &Connection, principal: &Principal, path: &str) -> Result<Vec<String>, OpError> {
    let parts: Vec<String> = path
        .split('/')
        .map(folded)
        .filter(|part| !part.is_empty())
        .collect();
    let Some((last, above)) = parts.split_last() else { return Ok(Vec::new()) };
    // A title may itself hold a `/`, such as "CI/CD", so the whole path is
    // also tried as one title.
    let mut named: Vec<(String, String, &[String])> =
        entries_titled(db, last, "")?.into_iter().map(|(id, area_id)| (id, area_id, above)).collect();
    if !above.is_empty() {
        named.extend(entries_titled(db, path, "")?.into_iter().map(|(id, area_id)| (id, area_id, &[][..])));
    }
    let mut pages = Vec::new();
    for (id, area_id, above) in named {
        match tree::readable_entry(db, principal, &id, None) {
            Ok(_) => {}
            Err(OpError::NotFound(_)) => continue,
            Err(error) => return Err(error),
        }
        if !above.is_empty() {
            let area = match super::areas::readable_area(db, principal, &area_id) {
                Ok(area) => area,
                Err(OpError::NotFound(_)) => continue,
                Err(error) => return Err(error),
            };
            let shown: Vec<String> = std::iter::once(area.name)
                .chain(tree::path_to(db, principal, &id)?.into_iter().map(|entry| entry.title))
                .map(|title| folded(&title))
                .collect();
            if !shown.ends_with(above) {
                continue;
            }
        }
        pages.extend(tree::pages_in_subtree(db, &id)?);
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use crate::ops::areas::{create_area, Area, NewArea};
    use crate::ops::content::{replace_page, NewContent};
    use crate::ops::grants::{break_inheritance, set_grant, GrantHolder, InheritanceOf, SetGrant};
    use crate::ops::permissions::Role;
    use crate::ops::search::{search, SearchQuery};
    use crate::ops::testing::{fresh, give_role, member};
    use crate::ops::tree::{create_folder, create_page, NewEntry, NewPage};
    use crate::ops::{Core, Principal};

    fn area(core: &Core, admin: &Principal, name: &str) -> Area {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output
    }

    fn folder(core: &Core, writer: &Principal, area: &Area, parent: Option<&str>, title: &str) -> String {
        let entry = NewEntry { area_id: area.id.clone(), parent_id: parent.map(String::from), title: title.into() };
        create_folder(core, writer, entry).unwrap().output.id
    }

    fn page(core: &Core, writer: &Principal, area: &Area, parent: Option<&str>, title: &str, markdown: &str) -> String {
        let entry = NewEntry { area_id: area.id.clone(), parent_id: parent.map(String::from), title: title.into() };
        let markdown = (!markdown.is_empty()).then(|| markdown.to_string());
        let id = create_page(core, writer, NewPage::with_markdown(entry, markdown)).unwrap().output.id;
        // Saved, as the editing server saves a Page, so the index reads its content.
        core.let_go_of_page(&id).unwrap();
        id
    }

    /// The titles found, in order, once the index has caught up.
    fn found(core: &Core, principal: &Principal, query: &str) -> Vec<String> {
        core.catch_up_search().unwrap();
        let input = SearchQuery { query: query.into(), area_id: None, limit: None };
        let results = search(core, principal, input).unwrap().output.results;
        results.into_iter().map(|result| result.title).collect()
    }

    fn sorted(mut titles: Vec<String>) -> Vec<String> {
        titles.sort();
        titles
    }

    #[test]
    fn path_finds_the_pages_beneath_a_folder_or_page_by_its_title_and_those_above_it() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let runbooks = folder(&core, &grace, &engineering, None, "Runbooks");
        let database = folder(&core, &grace, &engineering, Some(&runbooks), "Database");
        page(&core, &grace, &engineering, Some(&runbooks), "Deploy", "");
        page(&core, &grace, &engineering, Some(&database), "Restore", "");
        let guide = page(&core, &grace, &engineering, None, "Guide", "");
        page(&core, &grace, &engineering, Some(&guide), "Setup", "");
        let sales = area(&core, &grace, "Sales");
        let other = folder(&core, &grace, &sales, None, "Runbooks");
        page(&core, &grace, &sales, Some(&other), "Call script", "");

        assert_eq!(sorted(found(&core, &grace, "path:runbooks")), ["Call script", "Deploy", "Restore"]);
        assert_eq!(found(&core, &grace, "path:Database"), ["Restore"]);
        assert_eq!(found(&core, &grace, "path:Runbooks/Database"), ["Restore"]);
        assert_eq!(sorted(found(&core, &grace, "path:Engineering/Runbooks")), ["Deploy", "Restore"]);
        assert_eq!(found(&core, &grace, r#"path:"engineering / runbooks / database""#), ["Restore"]);
        assert_eq!(sorted(found(&core, &grace, "path:Guide")), ["Guide", "Setup"]);
        assert!(found(&core, &grace, "path:Sales/Database").is_empty());
        assert!(found(&core, &grace, "path:Nowhere").is_empty());
        assert_eq!(sorted(found(&core, &grace, "path:Runbooks -path:Database")), ["Call script", "Deploy"]);
        assert_eq!(sorted(found(&core, &grace, "path:Database OR path:Guide")), ["Guide", "Restore", "Setup"]);
    }

    #[test]
    fn path_finds_a_folder_whose_title_holds_a_slash() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let pipelines = folder(&core, &grace, &engineering, None, "CI/CD");
        page(&core, &grace, &engineering, Some(&pipelines), "Release train", "");
        page(&core, &grace, &engineering, None, "CD", "");

        assert_eq!(found(&core, &grace, r#"path:"CI/CD""#), ["Release train"]);
        assert_eq!(found(&core, &grace, "path:ci/cd"), ["Release train"]);
        assert_eq!(found(&core, &grace, "path:CD"), ["CD"]);
    }

    #[test]
    fn path_never_matches_by_the_title_of_what_the_caller_cannot_read() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let linus = member(&core, "Linus", false);
        let secret = area(&core, &grace, "Secret");
        let hidden = folder(&core, &grace, &secret, None, "Hidden");
        let plan = page(&core, &grace, &secret, Some(&hidden), "Plan", "");
        let Principal::Member { id: linus_id, .. } = &linus else { unreachable!() };
        break_inheritance(&core, &grace, InheritanceOf { entry_id: plan.clone() }).unwrap();
        let holder = GrantHolder::Member { member_id: linus_id.clone() };
        set_grant(&core, &grace, SetGrant { area_id: secret.id.clone(), entry_id: Some(plan), holder, role: Role::Read }).unwrap();

        assert_eq!(found(&core, &linus, "path:Plan"), ["Plan"]);
        assert!(found(&core, &linus, "path:Hidden").is_empty());
        assert!(found(&core, &linus, "path:Hidden/Plan").is_empty());
        // The Area's name is shown with the Page, so it may lead the path.
        assert_eq!(found(&core, &linus, "path:Secret/Plan"), ["Plan"]);
        assert_eq!(found(&core, &grace, "path:Secret/Hidden/Plan"), ["Plan"]);
    }

    #[test]
    fn status_finds_a_status_in_the_content_by_its_text_whatever_its_case() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        page(&core, &grace, &engineering, None, "Migration", "State: :status[ON  Track]{color=green}\n");
        page(&core, &grace, &engineering, None, "Launch", "State: :status[Done]{color=blue}\n");
        page(&core, &grace, &engineering, None, "Notes", "We are on track and done.\n");

        assert_eq!(found(&core, &grace, r#"status:"on track""#), ["Migration"]);
        assert_eq!(found(&core, &grace, "status:DONE"), ["Launch"]);
        assert!(found(&core, &grace, "status:track").is_empty());
        assert_eq!(found(&core, &grace, "done -status:done"), ["Notes"]);
    }

    #[test]
    fn by_finds_the_pages_whose_newest_version_holds_changes_of_that_person() {
        let core = fresh();
        let grace = member(&core, "Grace Hopper", false);
        let dennis = member(&core, "Dennis", false);
        let engineering = area(&core, &grace, "Engineering");
        give_role(&core, &engineering.id, &dennis, Role::Write);
        let compiler = page(&core, &grace, &engineering, None, "Compiler", "First.");
        page(&core, &grace, &engineering, None, "Cobol", "First.");
        page(&core, &grace, &engineering, None, "Untouched", "");
        replace_page(&core, &dennis, NewContent { page_id: compiler, markdown: "Second.".into() }).unwrap();

        assert_eq!(found(&core, &grace, "by:grace"), ["Cobol"]);
        assert_eq!(found(&core, &grace, "by:hopper"), ["Cobol"]);
        assert_eq!(found(&core, &grace, r#"by:"grace  hopper""#), ["Cobol"]);
        assert_eq!(found(&core, &grace, "by:me"), ["Cobol"]);
        assert_eq!(found(&core, &dennis, "by:me"), ["Compiler"]);
        assert_eq!(found(&core, &grace, "by:Dennis"), ["Compiler"]);
        assert!(found(&core, &grace, "by:gra").is_empty());
        assert!(found(&core, &grace, "by:Linus").is_empty());
    }

    #[test]
    fn by_finds_the_pages_an_agent_wrote_through_a_members_token_by_either_name() {
        use crate::ops::tokens::{create_token, principal_for_token, NewToken};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let input = NewToken { name: "Claude".into(), read_only: false, area_ids: None, expires_at: None, agent_id: None };
        let value = create_token(&core, &grace, input).unwrap().output.value;
        let claude = principal_for_token(&core, &value).unwrap().unwrap();
        let engineering = area(&core, &grace, "Engineering");
        page(&core, &claude, &engineering, None, "Runbook", "Restart it.");
        page(&core, &grace, &engineering, None, "Notes", "By hand.");

        assert_eq!(found(&core, &grace, "by:claude"), ["Runbook"]);
        assert_eq!(sorted(found(&core, &grace, "by:grace")), ["Notes", "Runbook"]);
    }

    #[test]
    fn who_wrote_a_page_and_whether_it_has_comments_is_not_found_without_an_account() {
        use crate::ops::comments::{add_comment, NewComment};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let handbook = area(&core, &grace, "Handbook");
        let guides = folder(&core, &grace, &handbook, None, "Guides");
        let install = page(&core, &grace, &handbook, Some(&guides), "Install", "Run it.");
        let comment: NewComment = serde_json::from_value(serde_json::json!({ "page_id": install, "text": "Which version?" })).unwrap();
        add_comment(&core, &grace, comment).unwrap();
        let link = Principal::ShareReader { link_id: "link".into(), root_id: guides };

        assert_eq!(found(&core, &link, "install"), ["Install"]);
        assert!(found(&core, &link, "by:grace").is_empty());
        assert!(found(&core, &link, "has:comment").is_empty());
        assert_eq!(found(&core, &grace, "by:grace"), ["Install"]);
        assert_eq!(found(&core, &grace, "has:comment"), ["Install"]);
    }

    #[test]
    fn updated_and_created_find_the_pages_of_a_period() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        // The test clock starts at 2023-11-14 22:13:20 UTC.
        let old = page(&core, &grace, &engineering, None, "Old", "First.");
        page(&core, &grace, &engineering, None, "Empty", "");
        core.advance(30 * 86_400);
        page(&core, &grace, &engineering, None, "December", "First.");
        replace_page(&core, &grace, NewContent { page_id: old, markdown: "Again.".into() }).unwrap();

        assert_eq!(sorted(found(&core, &grace, "created:2023-11")), ["Empty", "Old"]);
        assert_eq!(found(&core, &grace, "created:>2023-11-14"), ["December"]);
        assert_eq!(sorted(found(&core, &grace, "created:<=2023-11-14")), ["Empty", "Old"]);
        assert_eq!(sorted(found(&core, &grace, "updated:2023-12-14")), ["December", "Old"]);
        assert_eq!(found(&core, &grace, "updated:<2023-12"), ["Empty"]);
        assert_eq!(sorted(found(&core, &grace, "updated:2023")), ["December", "Empty", "Old"]);
        assert!(found(&core, &grace, "updated:>=2024").is_empty());
        assert_eq!(found(&core, &grace, "created:2023-11 -updated:2023-12"), ["Empty"]);
    }

    #[test]
    fn has_and_is_find_attachments_open_threads_and_templates() {
        use crate::ops::attachments::{attach_file, NewAttachment};
        use crate::ops::comments::{add_comment, resolve_thread, NewComment, ThreadOfPage};
        use crate::ops::templates::{set_template, TemplateFor, TemplateMark};
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let engineering = area(&core, &grace, "Engineering");
        let diagram = page(&core, &grace, &engineering, None, "Diagram", "");
        let discussed = page(&core, &grace, &engineering, None, "Discussed", "Text.");
        let settled = page(&core, &grace, &engineering, None, "Settled", "Text.");
        let meeting = page(&core, &grace, &engineering, None, "Meeting notes", "");
        page(&core, &grace, &engineering, None, "Plain", "");
        attach_file(&core, &grace, NewAttachment { page_id: diagram, name: "flow.png".into(), content: "aGVsbG8=".into() }).unwrap();
        for page_id in [&discussed, &settled] {
            let comment: NewComment = serde_json::from_value(serde_json::json!({ "page_id": page_id, "text": "Why?" })).unwrap();
            let thread = add_comment(&core, &grace, comment).unwrap().output;
            if page_id == &settled {
                resolve_thread(&core, &grace, ThreadOfPage { page_id: settled.clone(), thread_id: thread.id }).unwrap();
            }
        }
        set_template(&core, &grace, TemplateMark { page_id: meeting, template: Some(TemplateFor::Area) }).unwrap();

        assert_eq!(found(&core, &grace, "has:attachment"), ["Diagram"]);
        assert_eq!(found(&core, &grace, "has:comment"), ["Discussed"]);
        assert_eq!(found(&core, &grace, "is:template"), ["Meeting notes"]);
        assert_eq!(found(&core, &grace, "meeting -is:template"), Vec::<String>::new());
        assert_eq!(sorted(found(&core, &grace, "has:attachment OR is:template")), ["Diagram", "Meeting notes"]);
    }

    #[test]
    fn links_to_finds_the_backlinks_of_the_pages_of_that_title_the_caller_can_read() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let linus = member(&core, "Linus", false);
        let engineering = area(&core, &grace, "Engineering");
        give_role(&core, &engineering.id, &linus, Role::Read);
        let plan = page(&core, &grace, &engineering, None, "Release plan", "");
        page(&core, &grace, &engineering, None, "Kickoff", &format!("See [the plan](turtle:{plan})."));
        page(&core, &grace, &engineering, None, "Unrelated", "Nothing.");
        let secret = area(&core, &grace, "Secret");
        let hidden = page(&core, &grace, &secret, None, "Hidden plan", "");
        page(&core, &grace, &engineering, None, "Leak", &format!("See [it](turtle:{hidden})."));

        assert_eq!(found(&core, &grace, r#"linksto:"release PLAN""#), ["Kickoff"]);
        assert_eq!(found(&core, &linus, r#"linksto:"Release plan""#), ["Kickoff"]);
        assert_eq!(found(&core, &grace, r#"linksto:"Hidden plan""#), ["Leak"]);
        assert!(found(&core, &linus, r#"linksto:"Hidden plan""#).is_empty());
        assert!(found(&core, &grace, "linksto:Nothing").is_empty());
    }
}
