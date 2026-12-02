//! What someone sees whose access differs on a Subtree from the rest of its
//! Area: a Subtree that broke Inheritance to let in fewer people, or more.
//! Every surface that lists or names Pages and Folders is asked here.

use super::accounts::Nothing;
use super::areas::{create_area, get_area, list_areas, AreaId, NewArea};
use super::grants::{break_inheritance, set_grant, remove_grant, GrantHolder, InheritanceOf, RemoveGrant, SetGrant};
use super::permissions::Role;
use super::testing::{fresh, member, TestCore};
use super::tree::{create_folder, create_page, get_page, get_tree, Entry, NewEntry, PageId, TreeOfArea};
use super::{Core, Principal};

/// An Area "Engineering" of Grace's, where Ken has Write, holding:
///
/// - Internal (Folder)
///   - Handbook (Folder), restricted: only Grace, the Area's Admin, and Lin,
///     who has Write there and nothing on the rest of the Area.
///     - Salaries (Page)
///     - Onboarding (Page)
/// - Roadmap (Page)
struct Fixture {
    core: TestCore,
    grace: Principal,
    ken: Principal,
    lin: Principal,
    area_id: String,
    handbook: String,
    salaries: String,
    onboarding: String,
    roadmap: String,
}

fn holder(principal: &Principal) -> GrantHolder {
    let Principal::Member { id, .. } = principal else { panic!("not a Member") };
    GrantHolder::Member { member_id: id.clone() }
}

fn fixture() -> Fixture {
    let core = fresh();
    let grace = member(&core, "Grace", false);
    let ken = member(&core, "Ken", false);
    let lin = member(&core, "Lin", false);
    let area_id = create_area(&core, &grace, NewArea { name: "Engineering".into() }).unwrap().output.id;
    let grant = |area_id: &str, entry_id: Option<&str>, who: &Principal, role| SetGrant {
        area_id: area_id.into(),
        entry_id: entry_id.map(Into::into),
        holder: holder(who),
        role,
    };
    set_grant(&core, &grace, grant(&area_id, None, &ken, Role::Write)).unwrap();
    let at = |parent_id: Option<&str>, title: &str| NewEntry { area_id: area_id.clone(), parent_id: parent_id.map(Into::into), title: title.into() };
    let internal = create_folder(&core, &grace, at(None, "Internal")).unwrap().output.id;
    let handbook = create_folder(&core, &grace, at(Some(&internal), "Handbook")).unwrap().output.id;
    let salaries = create_page(&core, &grace, at(Some(&handbook), "Salaries").into()).unwrap().output.id;
    let onboarding = create_page(&core, &grace, at(Some(&handbook), "Onboarding").into()).unwrap().output.id;
    let roadmap = create_page(&core, &grace, at(None, "Roadmap").into()).unwrap().output.id;
    break_inheritance(&core, &grace, InheritanceOf { entry_id: handbook.clone() }).unwrap();
    remove_grant(&core, &grace, RemoveGrant { area_id: area_id.clone(), entry_id: Some(handbook.clone()), holder: holder(&ken) }).unwrap();
    set_grant(&core, &grace, grant(&area_id, Some(&handbook), &lin, Role::Write)).unwrap();
    Fixture { core, grace, ken, lin, area_id, handbook, salaries, onboarding, roadmap }
}

/// The tree as titles, children indented by two spaces, each with the Role shown.
fn outline(core: &Core, principal: &Principal, area_id: &str) -> Vec<String> {
    fn walk(entries: &[Entry], depth: usize, out: &mut Vec<String>) {
        for entry in entries {
            out.push(format!("{}{} ({:?})", "  ".repeat(depth), entry.title, entry.role));
            walk(&entry.children, depth + 1, out);
        }
    }
    let tree = get_tree(core, principal, TreeOfArea { area_id: area_id.into() }).unwrap().output;
    let mut out = Vec::new();
    walk(&tree.entries, 0, &mut out);
    out
}

#[test]
fn someone_with_access_to_only_a_subtree_sees_the_area_by_name_with_that_subtree_at_the_top() {
    let f = fixture();

    let listed = list_areas(&f.core, &f.lin, Nothing {}).unwrap().output.areas;
    let engineering = listed.iter().find(|area| area.id == f.area_id).expect("Lin sees the Area");
    assert_eq!((engineering.name.as_str(), engineering.partial), ("Engineering", true));
    let area = get_area(&f.core, &f.lin, AreaId { id: f.area_id.clone() }).unwrap().output;
    assert!(area.partial);

    assert_eq!(outline(&f.core, &f.lin, &f.area_id), ["Handbook (Write)", "  Salaries (Write)", "  Onboarding (Write)"]);
    let page = get_page(&f.core, &f.lin, PageId { id: f.salaries.clone() }).unwrap().output;
    assert_eq!(page.role, Role::Write);
    assert_eq!(page.path.iter().map(|entry| entry.title.as_str()).collect::<Vec<_>>(), ["Handbook"]);
    assert_eq!(get_page(&f.core, &f.lin, PageId { id: f.roadmap.clone() }).unwrap_err().kind(), "not_found");
}

#[test]
fn someone_the_subtree_leaves_out_sees_the_rest_of_the_area_without_it() {
    let f = fixture();

    assert_eq!(outline(&f.core, &f.ken, &f.area_id), ["Internal (Write)", "Roadmap (Write)"]);
    assert!(!get_area(&f.core, &f.ken, AreaId { id: f.area_id.clone() }).unwrap().output.partial);
    assert_eq!(
        outline(&f.core, &f.grace, &f.area_id),
        ["Internal (Admin)", "  Handbook (Admin)", "    Salaries (Admin)", "    Onboarding (Admin)", "Roadmap (Admin)"]
    );
}

#[test]
fn search_finds_only_what_someone_can_read_and_names_no_folder_above_it_they_cannot() {
    use super::search::{search, SearchQuery};
    let f = fixture();
    let found = |who: &Principal, query: &str| {
        f.core.catch_up_search().unwrap();
        let input = SearchQuery { query: query.into(), area_id: None, limit: None };
        let results = search(&f.core, who, input).unwrap().output.results;
        results.into_iter().map(|result| (result.title, result.path)).collect::<Vec<_>>()
    };

    assert_eq!(found(&f.lin, "salaries"), [("Salaries".to_string(), vec!["Handbook".to_string()])]);
    assert!(found(&f.ken, "salaries").is_empty());
    assert_eq!(found(&f.grace, "salaries"), [("Salaries".to_string(), vec!["Internal".to_string(), "Handbook".to_string()])]);
}

#[test]
fn the_trash_shows_and_restores_only_what_someone_could_read_outside_it() {
    use super::trash::{get_trash, move_to_trash, restore_from_trash, EntryId, TrashOfArea};
    let f = fixture();
    move_to_trash(&f.core, &f.grace, EntryId { id: f.salaries.clone() }).unwrap();
    move_to_trash(&f.core, &f.grace, EntryId { id: f.roadmap.clone() }).unwrap();
    let trash = |who: &Principal| {
        let list = get_trash(&f.core, who, TrashOfArea { area_id: f.area_id.clone() }).unwrap().output;
        list.entries.into_iter().map(|entry| (entry.title, entry.was_beneath)).collect::<Vec<_>>()
    };

    assert_eq!(trash(&f.ken), [("Roadmap".to_string(), Vec::<String>::new())]);
    let tree = get_tree(&f.core, &f.ken, TreeOfArea { area_id: f.area_id.clone() }).unwrap().output;
    assert_eq!(tree.trash, Some(1));
    assert_eq!(restore_from_trash(&f.core, &f.ken, EntryId { id: f.salaries.clone() }).unwrap_err().kind(), "not_found");
    assert_eq!(trash(&f.grace).len(), 2);
}

#[test]
fn recent_pages_and_tags_leave_out_what_someone_cannot_read() {
    use super::content::{replace_page, NewContent};
    use super::recent::{list_recent_pages, RecentPagesQuery};
    use super::tags::{add_tag, list_tags, PageTag};
    let f = fixture();
    for page in [&f.salaries, &f.roadmap] {
        replace_page(&f.core, &f.grace, NewContent { page_id: page.clone(), markdown: "Text.".into() }).unwrap();
    }
    add_tag(&f.core, &f.grace, PageTag { page_id: f.salaries.clone(), tag: "pay".into() }).unwrap();
    let recent = |who: &Principal| {
        let pages = list_recent_pages(&f.core, who, RecentPagesQuery { limit: None }).unwrap().output.pages;
        pages.into_iter().map(|page| page.title).collect::<Vec<_>>()
    };
    let tags = |who: &Principal| list_tags(&f.core, who, Nothing {}).unwrap().output.tags;

    assert_eq!(recent(&f.lin), ["Salaries"]);
    assert_eq!(recent(&f.ken), ["Roadmap"]);
    assert_eq!(tags(&f.lin), ["pay"]);
    assert!(tags(&f.ken).is_empty());
}

#[test]
fn someone_with_write_on_only_a_subtree_has_a_trash_of_what_they_deleted_there() {
    use super::trash::{get_trash, move_to_trash, restore_from_trash, EntryId, TrashOfArea};
    let f = fixture();
    move_to_trash(&f.core, &f.lin, EntryId { id: f.onboarding.clone() }).unwrap();
    move_to_trash(&f.core, &f.grace, EntryId { id: f.roadmap.clone() }).unwrap();

    let listed = get_trash(&f.core, &f.lin, TrashOfArea { area_id: f.area_id.clone() }).unwrap().output.entries;
    let shown: Vec<_> = listed.into_iter().map(|entry| (entry.title, entry.was_beneath)).collect();
    assert_eq!(shown, [("Onboarding".to_string(), vec!["Handbook".to_string()])]);
    assert_eq!(get_tree(&f.core, &f.lin, TreeOfArea { area_id: f.area_id.clone() }).unwrap().output.trash, Some(1));
    restore_from_trash(&f.core, &f.lin, EntryId { id: f.onboarding.clone() }).unwrap();
    assert_eq!(outline(&f.core, &f.lin, &f.area_id), ["Handbook (Write)", "  Salaries (Write)", "  Onboarding (Write)"]);
}

#[test]
fn a_guest_a_standalone_agent_and_a_token_see_the_same_part_of_the_area() {
    use super::testing::guest;
    use super::TokenLimits;
    let f = fixture();
    let ines = guest(&f.core, "Ines");
    let reviewer = super::agents::create_agent(&f.core, &member(&f.core, "Ada", true), super::agents::NewAgent { name: "Reviewer".into() })
        .unwrap()
        .output
        .id;
    let robot = Principal::Agent { id: reviewer.clone(), token: TokenLimits { id: "t1".into(), read_only: false, areas: None } };
    for holder in [holder(&ines), GrantHolder::Agent { agent_id: reviewer }] {
        let input = SetGrant { area_id: f.area_id.clone(), entry_id: Some(f.handbook.clone()), holder, role: Role::Read };
        set_grant(&f.core, &f.grace, input).unwrap();
    }

    let expected = ["Handbook (Read)", "  Salaries (Read)", "  Onboarding (Read)"];
    assert_eq!(outline(&f.core, &ines, &f.area_id), expected);
    assert_eq!(outline(&f.core, &robot, &f.area_id), expected);
    // Lin's read-only Token holds Read where Lin holds Write; one for another Area reaches nothing here.
    let Principal::Member { id: lin_id, .. } = &f.lin else { unreachable!() };
    let through = |limits| Principal::Member { id: lin_id.clone(), workspace_admin: false, session: None, token: Some(limits) };
    let read_only = through(TokenLimits { id: "t2".into(), read_only: true, areas: None });
    assert_eq!(outline(&f.core, &read_only, &f.area_id), expected);
    let elsewhere = through(TokenLimits { id: "t3".into(), read_only: false, areas: Some(vec!["another-area".into()]) });
    assert!(list_areas(&f.core, &elsewhere, Nothing {}).unwrap().output.areas.iter().all(|area| area.id != f.area_id));
}

/// The titles of the entries that say they have Grants of their own, as someone sees the tree.
fn with_own_grants(core: &Core, principal: &Principal, area_id: &str) -> Vec<String> {
    fn walk(entries: &[Entry], out: &mut Vec<String>) {
        for entry in entries {
            if entry.own_grants {
                out.push(entry.title.clone());
            }
            walk(&entry.children, out);
        }
    }
    let tree = get_tree(core, principal, TreeOfArea { area_id: area_id.into() }).unwrap().output;
    let mut out = Vec::new();
    walk(&tree.entries, &mut out);
    out
}

#[test]
fn only_someone_who_can_administer_a_subtree_learns_that_it_has_grants_of_its_own() {
    let f = fixture();
    assert_eq!(with_own_grants(&f.core, &f.grace, &f.area_id), ["Handbook"]);
    assert!(with_own_grants(&f.core, &f.lin, &f.area_id).is_empty());
    assert!(with_own_grants(&f.core, &f.ken, &f.area_id).is_empty());

    let input = SetGrant { area_id: f.area_id.clone(), entry_id: Some(f.handbook.clone()), holder: holder(&f.lin), role: Role::Admin };
    set_grant(&f.core, &f.grace, input).unwrap();
    assert_eq!(with_own_grants(&f.core, &f.lin, &f.area_id), ["Handbook"]);
}

#[test]
fn moving_a_page_beneath_a_subtree_with_grants_of_its_own_says_who_can_read_it_now() {
    use super::moves::{move_entry, MoveEntry, Place};
    let f = fixture();
    let to = |parent_id: Option<&str>| Place { area_id: f.area_id.clone(), parent_id: parent_id.map(Into::into), before_id: None };

    let into = move_entry(&f.core, &f.grace, MoveEntry { id: f.roadmap.clone(), to: to(Some(&f.handbook)) }).unwrap().output;
    assert_eq!(into.readers, Some(vec!["Grace".to_string(), "Lin".to_string()]));
    let back = move_entry(&f.core, &f.grace, MoveEntry { id: f.roadmap.clone(), to: to(None) }).unwrap().output;
    assert_eq!(back.readers, Some(vec!["Grace".to_string(), "Ken".to_string()]));
    let within = move_entry(&f.core, &f.grace, MoveEntry { id: f.salaries.clone(), to: to(Some(&f.handbook)) }).unwrap().output;
    assert_eq!(within.readers, None);
    // Ken cannot read the Handbook, so he cannot move anything into it.
    let refused = move_entry(&f.core, &f.ken, MoveEntry { id: f.roadmap.clone(), to: to(Some(&f.handbook)) }).unwrap_err();
    assert_eq!(refused.kind(), "not_found");
}

#[test]
fn a_page_as_markdown_shows_no_access_for_a_link_to_what_someone_cannot_read() {
    use super::content::{get_page_markdown, replace_page, NewContent, OfPage};
    let f = fixture();
    let markdown = format!("See [x](turtle:{}).", f.roadmap);
    replace_page(&f.core, &f.grace, NewContent { page_id: f.salaries.clone(), markdown }).unwrap();

    let shown = get_page_markdown(&f.core, &f.lin, OfPage { page_id: f.salaries.clone() }).unwrap().output.markdown;
    assert_eq!(shown, format!("See [No access](turtle:{}).\n", f.roadmap));
}
