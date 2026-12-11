//! Duplicating a Page: a copy of it right after it, with its content, Tags
//! and copies of its Attachments, which owes it nothing afterwards.

use super::tree::{self, Entry, Kind, NewEntry, MAX_TITLE_LENGTH};
use super::{attachments, areas, Catalogue, Core, OpError, OpResult, Principal};
use rusqlite::OptionalExtension;
use schemars::JsonSchema;
use serde::Deserialize;

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "duplicate_page",
        "Makes a copy of a Page right after it, beneath the same parent, and returns it. The copy has the Page's content as it is now as its first Version, by the caller, with copies of the Page's Attachments, which its content shows and links to instead, and the Page's Tags. It has no Comments and no Grants of its own, as it inherits like any new Page, and is no Template; placeholders stay as they are. The Page alone is copied, without its Subpages. The copy is titled as given, or else like the Page followed by \" (copy)\". Needs the Read Role on the Page and the Write Role where it is.",
        duplicate_page,
    );
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PageToDuplicate {
    pub page_id: String,
    /// The title of the copy. If absent, the Page's title followed by
    /// " (copy)", the Page's title shortened as far as it must be to fit.
    #[serde(default)]
    pub title: Option<String>,
}

pub fn duplicate_page(core: &Core, principal: &Principal, input: PageToDuplicate) -> OpResult<Entry> {
    areas::signed_in(principal)?;
    let entry = {
        let db = core.db();
        let original = tree::readable_entry(&db, principal, &input.page_id, Some(Kind::Page))?;
        // None for a Page at the top of its Area.
        let parent_id: Option<String> = db
            .query_row(
                "SELECT parent.id FROM nodes JOIN nodes AS parent ON parent.id = nodes.parent_id
                 WHERE nodes.id = ?1 AND parent.parent_id IS NOT NULL",
                [&input.page_id],
                |row| row.get(0),
            )
            .optional()?;
        // Someone who reads the Page but not what it is beneath learns
        // nothing new from this: they know it is beneath something.
        tree::writable_parent(&db, principal, &original.area_id, parent_id.as_deref()).map_err(|refused| match refused {
            OpError::NotFound(_) | OpError::NotPermitted(_) => {
                OpError::NotPermitted("Only someone with the Write Role where the Page is can duplicate it.".into())
            }
            other => other,
        })?;
        // Checked before anything is created, so a refusal leaves nothing behind.
        if let Some(name) = attachments::larger_than_limit(core, &db, &input.page_id)? {
            let size = attachments::size_in_words(core.attachment_limit());
            return Err(OpError::InvalidInput(format!(
                "The Attachment {name} of this Page is larger than {size}, the most this Turtle accepts, so it was not duplicated. Remove it from the Page, or ask whoever runs Turtle to raise the limit."
            )));
        }
        let title = input.title.unwrap_or_else(|| copy_title(&original.title));
        NewEntry { area_id: original.area_id, parent_id, title }
    };
    let content = core.live().content(&input.page_id)?;
    let copy = super::templates::store_copy(core, principal, entry, &input.page_id, content, Some(&input.page_id))?;
    Ok(copy.into())
}

/// The title of a copy: the original's followed by " (copy)", the original's
/// shortened as far as it must be to stay within the longest title.
fn copy_title(title: &str) -> String {
    const MARK: &str = " (copy)";
    let room = MAX_TITLE_LENGTH - MARK.chars().count();
    let kept: String = title.chars().take(room).collect();
    format!("{}{MARK}", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::attachments::{attach_file, open_attachment, NewAttachment};
    use crate::ops::comments::{add_comment, list_comments, CommentsOfPage, NewComment};
    use crate::ops::content::{get_page_markdown, replace_page, NewContent, OfPage};
    use crate::ops::grants::{break_inheritance, InheritanceOf};
    use crate::ops::permissions::Role;
    use crate::ops::tags::{add_tag, PageTag};
    use crate::ops::templates::{set_template, TemplateFor, TemplateMark};
    use crate::ops::testing::{fresh, give_role, member, TestCore};
    use crate::ops::tree::{create_folder, create_page, get_page, get_tree, NewPage, PageId, TreeOfArea};
    use crate::ops::trash::{delete_from_trash, move_to_trash, EntryId};
    use crate::ops::versions::{list_versions, Author, VersionsOfPage};
    use crate::ops::{catalogue, TokenLimits};
    use base64::Engine;
    use serde_json::json;

    /// Ada, a Workspace Admin, with the Area Engineering, where Ken may write
    /// and Dennis may read.
    struct Setup {
        core: TestCore,
        ada: Principal,
        ken: Principal,
        dennis: Principal,
        engineering: String,
    }

    fn setup() -> Setup {
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let ken = member(&core, "Ken", false);
        let dennis = member(&core, "Dennis", false);
        let engineering = create_area(&core, &ada, NewArea { name: "Engineering".into() }).unwrap().output.id;
        give_role(&core, &engineering, &ken, Role::Write);
        give_role(&core, &engineering, &dennis, Role::Read);
        Setup { core, ada, ken, dennis, engineering }
    }

    fn page(s: &Setup, parent_id: Option<&str>, title: &str, markdown: &str) -> String {
        let entry = NewEntry { area_id: s.engineering.clone(), parent_id: parent_id.map(Into::into), title: title.into() };
        create_page(&s.core, &s.ada, NewPage::with_markdown(entry, Some(markdown.into()))).unwrap().output.id
    }

    fn duplicate(s: &Setup, by: &Principal, page_id: &str) -> Result<Entry, OpError> {
        duplicate_page(&s.core, by, PageToDuplicate { page_id: page_id.into(), title: None }).map(|reply| reply.output)
    }

    fn markdown_of(s: &Setup, reader: &Principal, page_id: &str) -> String {
        get_page_markdown(&s.core, reader, OfPage { page_id: page_id.into() }).unwrap().output.markdown
    }

    fn titles(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.title.as_str()).collect()
    }

    const MEETING: &str = "# Meeting\n\nState: :status[DRAFT]{color=yellow}\n\nOn :placeholder[Today's date]{fill=date}\n\n- [ ] Send the minutes\n";

    #[test]
    fn the_copy_has_the_content_and_tags_and_one_version_by_whoever_duplicated_it() {
        let s = setup();
        let original = page(&s, None, "Weekly", MEETING);
        add_tag(&s.core, &s.ada, PageTag { page_id: original.clone(), tag: "Meetings".into() }).unwrap();

        let copy = duplicate(&s, &s.ken, &original).unwrap();

        assert_eq!((copy.title.as_str(), copy.kind, copy.template, copy.own_grants), ("Weekly (copy)", Kind::Page, None, false));
        assert_eq!(markdown_of(&s, &s.dennis, &copy.id), MEETING, "placeholders stay as they are");
        let opened = get_page(&s.core, &s.ken, PageId { id: copy.id.clone() }).unwrap().output;
        assert_eq!(opened.tags, ["meetings"]);
        let versions = list_versions(&s.core, &s.ken, VersionsOfPage { page_id: copy.id.clone() }).unwrap().output.versions;
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].authors, [Author::Member { id: "member-ken".into(), name: "Ken".into() }]);
        assert_eq!(markdown_of(&s, &s.ken, &original), MEETING, "the original stays as it was");
    }

    #[test]
    fn the_copy_goes_right_after_the_original_and_not_its_subpages() {
        let s = setup();
        let folder = create_folder(&s.core, &s.ada, NewEntry { area_id: s.engineering.clone(), parent_id: None, title: "Docs".into() }).unwrap().output.id;
        page(&s, Some(&folder), "First", "");
        let original = page(&s, Some(&folder), "Second", "Two");
        page(&s, Some(&original), "Beneath", "");
        page(&s, Some(&folder), "Third", "");
        let last = page(&s, None, "Last at the top", "");

        let copy = duplicate(&s, &s.ken, &original).unwrap();
        duplicate(&s, &s.ken, &last).unwrap();

        assert!(copy.children.is_empty());
        let tree = get_tree(&s.core, &s.ken, TreeOfArea { area_id: s.engineering.clone() }).unwrap().output;
        assert_eq!(titles(&tree.entries), ["Docs", "Last at the top", "Last at the top (copy)"]);
        let docs = &tree.entries[0].children;
        assert_eq!(titles(docs), ["First", "Second", "Second (copy)", "Third"]);
        assert_eq!(titles(&docs[1].children), ["Beneath"]);
        assert!(docs[2].children.is_empty());
    }

    #[test]
    fn the_copy_is_titled_as_asked_or_shortened_to_fit_the_mark() {
        let s = setup();
        let long = "x".repeat(MAX_TITLE_LENGTH);
        let original = page(&s, None, &long, "");

        let marked = duplicate(&s, &s.ken, &original).unwrap();
        let asked = duplicate_page(&s.core, &s.ken, PageToDuplicate { page_id: original.clone(), title: Some("Kopie".into()) }).unwrap().output;
        let blank = duplicate_page(&s.core, &s.ken, PageToDuplicate { page_id: original, title: Some(" ".into()) }).unwrap_err();

        assert_eq!(marked.title, format!("{} (copy)", "x".repeat(MAX_TITLE_LENGTH - 7)));
        assert_eq!(asked.title, "Kopie");
        assert_eq!(blank.message(), "Enter a title.");
    }

    fn attach(s: &Setup, page_id: &str, name: &str, content: &[u8]) -> String {
        let content = base64::engine::general_purpose::STANDARD.encode(content);
        attach_file(&s.core, &s.ada, NewAttachment { page_id: page_id.into(), name: name.into(), content }).unwrap().output.id
    }

    #[test]
    fn pictures_and_files_show_in_the_copy_from_attachments_of_its_own_also_once_the_original_is_gone() {
        let s = setup();
        let original = page(&s, None, "Incident", "");
        let diagram = attach(&s, &original, "diagram.png", b"a diagram");
        let log = attach(&s, &original, "log.txt", b"a log");
        let markdown = format!("![Flow](/api/attachments/{diagram})\n\nSee [the log](/api/attachments/{log}).\n");
        replace_page(&s.core, &s.ada, NewContent { page_id: original.clone(), markdown }).unwrap();

        let copy = duplicate(&s, &s.ken, &original).unwrap();
        move_to_trash(&s.core, &s.ada, EntryId { id: original.clone() }).unwrap();
        delete_from_trash(&s.core, &s.ada, EntryId { id: original }).unwrap();

        let shown: Vec<String> = markdown_of(&s, &s.dennis, &copy.id)
            .split("/api/attachments/")
            .skip(1)
            .map(|rest| rest.chars().take_while(char::is_ascii_hexdigit).collect())
            .collect();
        assert_eq!(shown.len(), 2);
        let expected = [("diagram.png", b"a diagram".as_slice()), ("log.txt", b"a log".as_slice())];
        for (id, (name, content)) in shown.iter().zip(expected) {
            assert!(*id != diagram && *id != log, "{id} is a copy");
            let (attachment, read) = open_attachment(&s.core, &s.dennis, id).unwrap();
            assert_eq!((attachment.name.as_str(), attachment.page_id.as_str(), read.as_slice()), (name, copy.id.as_str(), content));
        }
    }

    #[test]
    fn the_copy_has_no_comments_no_grants_of_its_own_and_is_no_template() {
        let s = setup();
        let original = page(&s, None, "Runbook", "Steps\n");
        let comment = NewComment { page_id: original.clone(), text: "Looks good".into(), thread_id: None, quote: None, section: None, section_occurrence: None, anchor: None };
        add_comment(&s.core, &s.dennis, comment).unwrap();
        set_template(&s.core, &s.ada, TemplateMark { page_id: original.clone(), template: Some(TemplateFor::Area) }).unwrap();
        break_inheritance(&s.core, &s.ada, InheritanceOf { entry_id: original.clone() }).unwrap();

        let copy = duplicate(&s, &s.ada, &original).unwrap();

        assert_eq!((copy.template, copy.own_grants), (None, false));
        let comments = list_comments(&s.core, &s.ada, CommentsOfPage { page_id: copy.id.clone(), include_resolved: true }).unwrap().output;
        assert!(comments.threads.is_empty());
        assert_eq!(markdown_of(&s, &s.dennis, &copy.id), "Steps\n", "the copy inherits from where it is");
    }

    #[test]
    fn duplicating_needs_read_on_the_page_and_write_where_it_is() {
        let s = setup();
        let original = page(&s, None, "Plan", "");
        let outsider = member(&s.core, "Olga", false);
        let trashed = page(&s, None, "Old", "");
        move_to_trash(&s.core, &s.ada, EntryId { id: trashed.clone() }).unwrap();
        let folder = create_folder(&s.core, &s.ada, NewEntry { area_id: s.engineering.clone(), parent_id: None, title: "Docs".into() }).unwrap().output.id;

        assert_eq!(duplicate(&s, &s.dennis, &original).unwrap_err().kind(), "not_permitted");
        let hidden = duplicate(&s, &outsider, &original).unwrap_err();
        assert_eq!((hidden.kind(), hidden.message()), ("not_found", "There is no such Page."));
        assert_eq!(duplicate(&s, &s.ken, &trashed).unwrap_err().message(), "There is no such Page.");
        assert_eq!(duplicate(&s, &s.ken, &folder).unwrap_err().message(), "There is no such Page.");
        let tree = get_tree(&s.core, &s.ada, TreeOfArea { area_id: s.engineering.clone() }).unwrap().output;
        assert_eq!(titles(&tree.entries), ["Plan", "Docs"]);
    }

    #[test]
    fn a_page_trashed_or_deleted_while_it_is_duplicated_leaves_no_copy() {
        // What duplicate_page has checked by then: the Page was readable.
        let s = setup();
        let trashed = page(&s, None, "Old", "Steps\n");
        let deleted = page(&s, None, "Gone", "Steps\n");
        move_to_trash(&s.core, &s.ada, EntryId { id: trashed.clone() }).unwrap();
        move_to_trash(&s.core, &s.ada, EntryId { id: deleted.clone() }).unwrap();
        delete_from_trash(&s.core, &s.ada, EntryId { id: deleted.clone() }).unwrap();
        let nodes = || s.core.db().query_row("SELECT COUNT(*) FROM nodes", [], |row| row.get::<_, i64>(0)).unwrap();
        let before = nodes();

        for original in [&trashed, &deleted] {
            let entry = NewEntry { area_id: s.engineering.clone(), parent_id: None, title: "Copy".into() };
            let refused = super::super::templates::store_copy(&s.core, &s.ken, entry, original, Vec::new(), Some(original)).unwrap_err();
            assert_eq!((refused.kind(), refused.message()), ("not_found", "There is no such Page."));
        }

        assert_eq!(nodes(), before);
    }

    #[test]
    fn a_page_whose_attachment_is_over_the_limit_is_not_duplicated() {
        let s = setup();
        let original = page(&s, None, "Incident", "Steps");
        attach(&s, &original, "big.bin", b"too large");
        let mut core = s.core;
        core.core.set_attachment_limit(4);
        let s = Setup { core, ..s };

        let refused = duplicate(&s, &s.ken, &original).unwrap_err();

        assert_eq!(refused.kind(), "invalid_input");
        assert!(refused.message().contains("big.bin"), "{}", refused.message());
        let tree = get_tree(&s.core, &s.ken, TreeOfArea { area_id: s.engineering.clone() }).unwrap().output;
        assert_eq!(titles(&tree.entries), ["Incident"]);
    }

    #[test]
    fn the_copy_is_there_whole_or_not_at_all_when_a_step_fails() {
        // What the copy is given is stored in these tables.
        for failing in ["attachments", "page_tags", "versions"] {
            let s = setup();
            let original = page(&s, None, "Runbook", "Steps\n");
            page(&s, None, "Next", "");
            attach(&s, &original, "diagram.png", b"a diagram");
            add_tag(&s.core, &s.ada, PageTag { page_id: original.clone(), tag: "ops".into() }).unwrap();
            let count = |table: &str| s.core.db().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get::<_, i64>(0)).unwrap();
            let stored = || ["nodes", "attachments", "page_tags", "versions"].map(&count);
            let before = stored();
            let refuse = format!("CREATE TRIGGER refuse BEFORE INSERT ON {failing} BEGIN SELECT RAISE(ABORT, 'refused for the test'); END");
            s.core.db().execute_batch(&refuse).unwrap();

            assert_eq!(duplicate(&s, &s.ken, &original).unwrap_err().kind(), "internal", "{failing}");

            s.core.db().execute_batch("DROP TRIGGER refuse").unwrap();
            assert_eq!(stored(), before, "after {failing} failed");
            let tree = get_tree(&s.core, &s.ken, TreeOfArea { area_id: s.engineering.clone() }).unwrap().output;
            assert_eq!(titles(&tree.entries), ["Runbook", "Next"]);
        }
    }

    #[test]
    fn an_agent_duplicates_with_a_token_that_may_write_and_not_with_a_read_only_one() {
        let s = setup();
        let original = page(&s, None, "Runbook", "Steps\n");
        let through = |read_only: bool| Principal::Member {
            id: "member-ken".into(),
            workspace_admin: false,
            session: None,
            token: Some(TokenLimits { id: "token".into(), read_only, areas: None }),
        };
        let input = json!({"page_id": original});

        let refused = catalogue().call(&s.core, &through(true), "duplicate_page", input.clone()).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        let made = catalogue().call(&s.core, &through(false), "duplicate_page", input).unwrap().output;
        assert_eq!(made["title"], json!("Runbook (copy)"));
        assert_eq!(markdown_of(&s, &s.ken, made["id"].as_str().unwrap()), "Steps\n");
    }
}
