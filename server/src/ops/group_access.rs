//! What a Grant to a Group gives the Members in it, and what leaving the
//! Group, losing the Grant or deleting the Group takes away again, on every
//! surface that decides reading.

use super::accounts::Nothing;
use super::areas::{create_area, list_areas, NewArea};
use super::grants::{break_inheritance, list_grants, remove_grant, set_grant, GrantHolder, GrantsOfArea, InheritanceOf, RemoveGrant, SetGrant};
use super::groups::{add_group_member, create_group, delete_group, remove_group_member, Group, GroupId, GroupMembership, NewGroup};
use super::permissions::{self, Role};
use super::testing::{fresh, guest, member, TestCore};
use super::tree::{create_folder, create_page, get_page, get_tree, NewEntry, NewPage, PageId, TreeOfArea};
use super::{Core, Principal};

fn id_of(principal: &Principal) -> String {
    let Principal::Member { id, .. } = principal else { panic!("not a Member") };
    id.clone()
}

fn by_name(principal: &Principal) -> GrantHolder {
    GrantHolder::Member { member_id: id_of(principal) }
}

fn to_group(group: &Group) -> GrantHolder {
    GrantHolder::Group { group_id: group.id.clone() }
}

/// Ada, Workspace Admin; Grace, Admin of the Area "Engineering" with the
/// Page "Runbook", tagged "oncall"; Ken and Lin, Members in the Group
/// "Platform"; nobody holds a Grant there but Grace.
struct Fixture {
    core: TestCore,
    ada: Principal,
    grace: Principal,
    ken: Principal,
    lin: Principal,
    platform: Group,
    area_id: String,
    runbook: String,
}

fn fixture() -> Fixture {
    let core = fresh();
    let ada = member(&core, "Ada", true);
    let grace = member(&core, "Grace", false);
    let ken = member(&core, "Ken", false);
    let lin = member(&core, "Lin", false);
    let platform = create_group(&core, &ada, NewGroup { name: "Platform".into() }).unwrap().output;
    for who in [&ken, &lin] {
        add_group_member(&core, &ada, GroupMembership { group_id: platform.id.clone(), member_id: id_of(who) }).unwrap();
    }
    let area_id = create_area(&core, &grace, NewArea { name: "Engineering".into() }).unwrap().output.id;
    let entry = NewEntry { area_id: area_id.clone(), parent_id: None, title: "Runbook".into() };
    let runbook = create_page(&core, &grace, NewPage::with_markdown(entry, Some("Restart the frobnicator.".into()))).unwrap().output.id;
    let tag = super::tags::PageTag { page_id: runbook.clone(), tag: "oncall".into() };
    super::tags::add_tag(&core, &grace, tag).unwrap();
    Fixture { core, ada, grace, ken, lin, platform, area_id, runbook }
}

impl Fixture {
    fn give(&self, entry_id: Option<&str>, holder: GrantHolder, role: Role) {
        let input = SetGrant { area_id: self.area_id.clone(), entry_id: entry_id.map(Into::into), holder, role };
        set_grant(&self.core, &self.grace, input).unwrap();
    }

    fn role(&self, who: &Principal, node: &str) -> Option<Role> {
        permissions::role_on(&self.core.db(), who, node).unwrap()
    }

    fn leaves(&self, who: &Principal) {
        let removal = GroupMembership { group_id: self.platform.id.clone(), member_id: id_of(who) };
        remove_group_member(&self.core, &self.ada, removal).unwrap();
    }

    /// What `who` reaches of the Runbook on each surface that decides reading.
    fn reached(&self, who: &Principal) -> Vec<&'static str> {
        let core: &Core = &self.core;
        let mut reached = Vec::new();
        if get_page(core, who, PageId { id: self.runbook.clone() }).is_ok() {
            reached.push("page");
        }
        if get_tree(core, who, TreeOfArea { area_id: self.area_id.clone() }).is_ok_and(|tree| !tree.output.entries.is_empty()) {
            reached.push("tree");
        }
        if list_areas(core, who, Nothing {}).unwrap().output.areas.iter().any(|area| area.id == self.area_id) {
            reached.push("area list");
        }
        core.catch_up_search().unwrap();
        let query = super::search::SearchQuery { query: "runbook".into(), area_id: None, limit: None };
        if !super::search::search(core, who, query).unwrap().output.results.is_empty() {
            reached.push("search");
        }
        if super::tags::list_tags(core, who, Nothing {}).unwrap().output.tags.contains(&"oncall".to_string()) {
            reached.push("tags");
        }
        reached
    }
}

const EVERYWHERE: [&str; 5] = ["page", "tree", "area list", "search", "tags"];

#[test]
fn a_grant_to_a_group_on_an_area_gives_each_member_in_it_that_role() {
    let f = fixture();
    let root = super::tree::root_of(&f.core.db(), &f.area_id).unwrap();

    f.give(None, to_group(&f.platform), Role::Write);

    assert_eq!(f.role(&f.ken, &root), Some(Role::Write));
    assert_eq!(f.role(&f.lin, &f.runbook), Some(Role::Write));
    assert_eq!(f.reached(&f.ken), EVERYWHERE);
    let outsider = member(&f.core, "Olga", false);
    assert!(f.reached(&outsider).is_empty());
}

#[test]
fn a_grant_to_a_group_on_a_subtree_with_its_own_grants_gives_each_member_in_it_that_role() {
    let f = fixture();
    let entry = NewEntry { area_id: f.area_id.clone(), parent_id: None, title: "Handbook".into() };
    let handbook = create_folder(&f.core, &f.grace, entry).unwrap().output.id;
    break_inheritance(&f.core, &f.grace, InheritanceOf { entry_id: handbook.clone() }).unwrap();

    f.give(Some(&handbook), to_group(&f.platform), Role::Admin);

    assert_eq!(f.role(&f.ken, &handbook), Some(Role::Admin));
    assert_eq!(f.role(&f.ken, &f.runbook), None);
    let tree = get_tree(&f.core, &f.ken, TreeOfArea { area_id: f.area_id.clone() }).unwrap().output;
    assert_eq!(tree.entries.iter().map(|entry| entry.title.as_str()).collect::<Vec<_>>(), ["Handbook"]);
}

#[test]
fn the_highest_role_counts_and_leaving_the_group_leaves_the_role_given_by_name() {
    let f = fixture();
    f.give(None, by_name(&f.ken), Role::Read);
    f.give(None, to_group(&f.platform), Role::Write);
    assert_eq!(f.role(&f.ken, &f.runbook), Some(Role::Write));

    f.leaves(&f.ken);

    assert_eq!(f.role(&f.ken, &f.runbook), Some(Role::Read));
    assert_eq!(f.role(&f.lin, &f.runbook), Some(Role::Write));
}

/// A Member with a Token made while the Group gave them access.
fn with_token(f: &Fixture, who: &Principal) -> Principal {
    let input = super::tokens::NewToken { name: "Laptop".into(), read_only: false, area_ids: None, expires_at: None, agent_id: None };
    let value = super::tokens::create_token(&f.core, who, input).unwrap().output.value;
    super::tokens::principal_for_token(&f.core, &value).unwrap().unwrap()
}

#[test]
fn a_member_removed_from_the_group_reaches_nothing_only_the_group_gave_them_tokens_included() {
    let f = fixture();
    f.give(None, to_group(&f.platform), Role::Read);
    let ken_by_token = with_token(&f, &f.ken);
    assert_eq!(f.reached(&ken_by_token), EVERYWHERE);

    f.leaves(&f.ken);

    assert!(f.reached(&f.ken).is_empty());
    assert!(f.reached(&ken_by_token).is_empty());
    assert_eq!(f.reached(&f.lin), EVERYWHERE);
}

#[test]
fn removing_the_groups_grant_takes_its_access_away_at_once() {
    let f = fixture();
    f.give(None, to_group(&f.platform), Role::Read);
    let ken_by_token = with_token(&f, &f.ken);

    let removal = RemoveGrant { area_id: f.area_id.clone(), entry_id: None, holder: to_group(&f.platform) };
    remove_grant(&f.core, &f.grace, removal).unwrap();

    assert!(f.reached(&f.ken).is_empty());
    assert!(f.reached(&ken_by_token).is_empty());
}

#[test]
fn deleting_the_group_takes_its_access_and_its_grants_away() {
    let f = fixture();
    f.give(None, to_group(&f.platform), Role::Read);
    let ken_by_token = with_token(&f, &f.ken);
    let held = super::groups::get_group(&f.core, &f.ada, GroupId { id: f.platform.id.clone() }).unwrap().output;
    assert_eq!(held.granted_on, Some(1));

    delete_group(&f.core, &f.ada, GroupId { id: f.platform.id.clone() }).unwrap();

    assert!(f.reached(&f.ken).is_empty());
    assert!(f.reached(&ken_by_token).is_empty());
    let list = list_grants(&f.core, &f.grace, GrantsOfArea { area_id: f.area_id.clone(), entry_id: None }).unwrap().output;
    assert_eq!(list.grants.iter().map(|grant| grant.name.as_str()).collect::<Vec<_>>(), ["Grace"]);
}

#[test]
fn a_guest_sees_the_profile_of_a_member_who_shares_an_area_only_through_a_group_until_they_leave_it() {
    use super::profiles::{get_profile, ProfileId};
    let f = fixture();
    let gus = guest(&f.core, "Gus");
    f.give(None, by_name(&gus), Role::Read);
    f.give(None, to_group(&f.platform), Role::Read);
    let profile_of_ken = || get_profile(&f.core, &gus, ProfileId { id: id_of(&f.ken) });
    assert_eq!(profile_of_ken().unwrap().output.name, "Ken");

    f.leaves(&f.ken);

    assert_eq!(profile_of_ken().unwrap_err().kind(), "not_found");
}

#[test]
fn an_area_whose_only_admin_is_a_group_cannot_come_about() {
    let f = fixture();
    f.give(None, to_group(&f.platform), Role::Admin);

    let removal = RemoveGrant { area_id: f.area_id.clone(), entry_id: None, holder: by_name(&f.grace) };
    assert_eq!(remove_grant(&f.core, &f.grace, removal).unwrap_err().kind(), "conflict");
    let lowered = SetGrant { area_id: f.area_id.clone(), entry_id: None, holder: by_name(&f.grace), role: Role::Write };
    assert_eq!(set_grant(&f.core, &f.grace, lowered).unwrap_err().kind(), "conflict");

    // Through the Group, Ken is Admin of the Area and may step Grace down
    // once someone else holds Admin by name.
    f.give(None, by_name(&f.lin), Role::Admin);
    let removal = RemoveGrant { area_id: f.area_id.clone(), entry_id: None, holder: by_name(&f.grace) };
    remove_grant(&f.core, &f.ken, removal).unwrap();
}

#[test]
fn the_grants_list_names_the_members_in_a_group_and_offers_the_groups() {
    let f = fixture();
    let design = create_group(&f.core, &f.ada, NewGroup { name: "Design".into() }).unwrap().output;
    f.give(None, to_group(&f.platform), Role::Write);

    let list = list_grants(&f.core, &f.grace, GrantsOfArea { area_id: f.area_id.clone(), entry_id: None }).unwrap().output;

    let shown: Vec<_> = list.grants.iter().map(|grant| (grant.name.as_str(), grant.role, grant.group_members.clone())).collect();
    assert_eq!(shown, [("Grace", Role::Admin, None), ("Platform", Role::Write, Some(vec!["Ken".to_string(), "Lin".to_string()]))]);
    let offered: Vec<_> = list.groups.iter().map(|group| (group.name.as_str(), group.member_count)).collect();
    assert_eq!(offered, [("Design", 0), ("Platform", 2)]);
    assert_eq!(design.members.len(), 0);
}

#[test]
fn a_standalone_agent_that_is_admin_is_not_told_who_is_in_a_group_nor_offered_one() {
    let f = fixture();
    let reviewer = super::agents::create_agent(&f.core, &f.ada, super::agents::NewAgent { name: "Reviewer".into() }).unwrap().output;
    f.give(None, GrantHolder::Agent { agent_id: reviewer.id.clone() }, Role::Admin);
    f.give(None, to_group(&f.platform), Role::Read);
    let input = super::tokens::NewToken { name: "Reviewer".into(), read_only: false, area_ids: None, expires_at: None, agent_id: Some(reviewer.id) };
    let value = super::tokens::create_token(&f.core, &f.ada, input).unwrap().output.value;
    let agent = super::tokens::principal_for_token(&f.core, &value).unwrap().unwrap();

    let list = list_grants(&f.core, &agent, GrantsOfArea { area_id: f.area_id.clone(), entry_id: None }).unwrap().output;

    assert!(list.groups.is_empty());
    assert!(list.grants.iter().all(|grant| grant.group_members.is_none()));
}

#[test]
fn breaking_inheritance_copies_a_groups_grant_and_moving_to_another_area_drops_it() {
    let f = fixture();
    f.give(None, to_group(&f.platform), Role::Write);
    let entry = NewEntry { area_id: f.area_id.clone(), parent_id: None, title: "Handbook".into() };
    let handbook = create_folder(&f.core, &f.grace, entry).unwrap().output.id;

    let copied = break_inheritance(&f.core, &f.grace, InheritanceOf { entry_id: handbook.clone() }).unwrap().output;

    assert!(copied.grants.iter().any(|grant| grant.holder == to_group(&f.platform) && grant.role == Role::Write));
    assert_eq!(f.role(&f.ken, &handbook), Some(Role::Write));
    let other = create_area(&f.core, &f.grace, NewArea { name: "Archive".into() }).unwrap().output.id;
    let moving = super::moves::MoveEntry { id: handbook.clone(), to: super::moves::Place { area_id: other, parent_id: None, before_id: None } };
    super::moves::move_entry(&f.core, &f.grace, moving).unwrap();
    assert_eq!(f.role(&f.ken, &handbook), None);
}

#[test]
fn a_group_can_be_given_a_role_only_if_it_exists() {
    let f = fixture();
    let input = SetGrant {
        area_id: f.area_id.clone(),
        entry_id: None,
        holder: GrantHolder::Group { group_id: "made-up".into() },
        role: Role::Read,
    };
    assert_eq!(set_grant(&f.core, &f.grace, input).unwrap_err().kind(), "not_found");
}

#[test]
fn moving_into_a_groups_subtree_names_the_group_to_a_member_and_its_members_to_a_guest() {
    use super::moves::{move_entry, MoveEntry, Place};
    let f = fixture();
    let gus = guest(&f.core, "Gus");
    f.give(None, by_name(&gus), Role::Write);
    let entry = NewEntry { area_id: f.area_id.clone(), parent_id: None, title: "Handbook".into() };
    let handbook = create_folder(&f.core, &f.grace, entry).unwrap().output.id;
    break_inheritance(&f.core, &f.grace, InheritanceOf { entry_id: handbook.clone() }).unwrap();
    f.give(Some(&handbook), to_group(&f.platform), Role::Read);
    let empty = create_group(&f.core, &f.ada, NewGroup { name: "Nobody yet".into() }).unwrap().output;
    f.give(Some(&handbook), to_group(&empty), Role::Read);
    let to = |parent_id: Option<&str>| Place { area_id: f.area_id.clone(), parent_id: parent_id.map(Into::into), before_id: None };

    let by_guest = move_entry(&f.core, &gus, MoveEntry { id: f.runbook.clone(), to: to(Some(&handbook)) }).unwrap().output;
    assert_eq!(by_guest.readers, Some(vec!["Grace".to_string(), "Gus".to_string(), "Ken".to_string(), "Lin".to_string()]));

    move_entry(&f.core, &f.grace, MoveEntry { id: f.runbook.clone(), to: to(None) }).unwrap();
    let by_member = move_entry(&f.core, &f.grace, MoveEntry { id: f.runbook.clone(), to: to(Some(&handbook)) }).unwrap().output;
    assert_eq!(by_member.readers, Some(vec!["Grace".to_string(), "Gus".to_string(), "Platform (Group)".to_string()]));
}
