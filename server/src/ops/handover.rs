//! Handing a deactivated Member's Personal Area over to another Area, so
//! that what a departed colleague wrote is not lost (ADR-0008).

use super::accounts::random_hex;
use super::areas::{self, Area};
use super::tree::{self, Kind};
use super::{Catalogue, Core, OpError, OpResult, Principal};
use rusqlite::OptionalExtension;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "hand_over_personal_area",
        "Moves everything in a deactivated Member's Personal Area, the Trash included, into a new Folder named after them at the top of an Area the caller chooses; access to it then follows that Area. It is all or nothing, and the content is not shown on the way. The Member's Personal Area is empty afterwards, also if they are reactivated. Refused for an active Member. Only for a Workspace Admin.",
        hand_over_personal_area,
    );
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HandOver {
    /// The deactivated Member whose Personal Area is handed over.
    pub member_id: String,
    /// The Area it goes to; not a Personal Area.
    pub area_id: String,
}

/// Where a Personal Area's content went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct HandedOver {
    /// The Area it went to.
    pub area: Area,
    /// The new Folder at the top of that Area that holds it all.
    pub folder_id: String,
    /// The Folder's title: the Member's name.
    pub title: String,
}

pub fn hand_over_personal_area(core: &Core, principal: &Principal, input: HandOver) -> OpResult<HandedOver> {
    areas::signed_in(principal)?;
    let mut db = core.db();
    // Everything goes at once or nothing does: a failure halfway must not
    // leave the content split between two Areas.
    let db = db.transaction()?;
    // The place is checked first, so an Area the caller cannot read stays
    // hidden whoever calls and whoever is named.
    areas::readable_area(&db, principal, &input.area_id)?;
    super::members::require_workspace_admin(principal)?;
    let (area, target_root) = tree::writable_parent(&db, principal, &input.area_id, None)?;
    if area.personal {
        return Err(OpError::NotPermitted(
            "A Personal Area can only be handed over to an Area others can be given Roles on. Choose another Area.".into(),
        ));
    }
    let (name, guest, active): (String, bool, bool) = db
        .query_row(
            "SELECT name, guest, deactivated_at IS NULL FROM members WHERE id = ?1",
            [&input.member_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| OpError::NotFound("There is no such Member.".into()))?;
    if active {
        return Err(OpError::Conflict(format!(
            "{name} is active, and their Personal Area is theirs alone. It can be handed over once they are deactivated."
        )));
    }
    let personal: Option<(String, String)> = db
        .query_row(
            "SELECT areas.id, nodes.id FROM areas JOIN nodes ON nodes.area_id = areas.id AND nodes.parent_id IS NULL
             WHERE areas.personal_member_id = ?1",
            [&input.member_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((personal_area, personal_root)) = personal.filter(|_| !guest) else {
        return Err(OpError::Conflict(format!("{name} is a Guest and has no Personal Area to hand over.")));
    };
    let mut statement = db.prepare("SELECT id, kind FROM nodes WHERE area_id = ?1 AND parent_id IS NOT NULL")?;
    let moving = statement
        .query_map([&personal_area], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(statement);
    if moving.is_empty() {
        return Err(OpError::Conflict(format!("{name}'s Personal Area holds nothing to hand over.")));
    }

    let folder_id = random_hex(16)?;
    db.execute(
        "INSERT INTO nodes (id, area_id, parent_id, kind, title, position, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, (SELECT COALESCE(MAX(position), 0) + 1 FROM nodes WHERE parent_id = ?3), ?6)",
        rusqlite::params![folder_id, area.id, target_root, Kind::Folder.stored(), name, core.now()],
    )?;
    // The top of the Personal Area, what is in its Trash included, goes
    // beneath the Folder in the order it had; what lies beneath goes along.
    db.execute(
        "UPDATE nodes SET parent_id = ?1 WHERE parent_id = ?2",
        rusqlite::params![folder_id, personal_root],
    )?;
    db.execute(
        "UPDATE nodes SET area_id = ?1 WHERE area_id = ?2 AND parent_id IS NOT NULL",
        rusqlite::params![area.id, personal_area],
    )?;
    // An import into the Personal Area can still be looked at and undone
    // where what it created is now.
    db.execute(
        "UPDATE imports SET area_id = ?1 WHERE area_id = ?2",
        rusqlite::params![area.id, personal_area],
    )?;
    db.commit()?;
    // Search keeps each Page's Area and place; access follows the Grants of
    // the Area it is in now.
    for (node, kind) in &moving {
        if Kind::from_stored(kind) == Some(Kind::Page) {
            core.page_changed(node);
        }
    }
    core.access_changed();
    Ok(HandedOver { area, folder_id, title: name }.into())
}

#[cfg(test)]
mod tests {
    use crate::ops::permissions::Role;
    use crate::ops::testing::{fresh, give_role, guest, member, personal_area, TestCore};
    use crate::ops::{catalogue, Catalogue, OpError, Principal};
    use serde_json::{json, Value};

    fn id_of(principal: &Principal) -> String {
        let Principal::Member { id, .. } = principal else { unreachable!() };
        id.clone()
    }

    struct World {
        core: TestCore,
        catalogue: Catalogue,
        ada: Principal,
        grace: Principal,
        /// Grace's Personal Area.
        personal: String,
        /// An ordinary Area Ada made, for the handover.
        archive: String,
    }

    impl World {
        fn call(&self, who: &Principal, operation: &str, input: Value) -> Result<Value, OpError> {
            self.catalogue.call(&self.core, who, operation, input).map(|reply| reply.output)
        }

        fn create(&self, who: &Principal, operation: &str, area_id: &str, parent_id: Option<&str>, title: &str) -> String {
            let created = self
                .call(who, operation, json!({"area_id": area_id, "parent_id": parent_id, "title": title}))
                .unwrap();
            created["id"].as_str().unwrap().to_string()
        }

        fn deactivate_grace(&self) -> Value {
            self.call(&self.ada, "deactivate_member", json!({"id": id_of(&self.grace)})).unwrap()
        }

        fn hand_over(&self, who: &Principal, area_id: &str) -> Result<Value, OpError> {
            self.call(who, "hand_over_personal_area", json!({"member_id": id_of(&self.grace), "area_id": area_id}))
        }

        /// Grace's entry in the Workspace Admin's list of Members.
        fn graces_entry(&self) -> Value {
            let list = self.call(&self.ada, "list_members", json!({})).unwrap();
            list["members"].as_array().unwrap().iter().find(|entry| entry["name"] == "Grace").unwrap().clone()
        }

        /// The titles of an Area's tree as someone sees it, nested Entries
        /// written beneath their parent as "parent/child".
        fn titles(&self, who: &Principal, area_id: &str) -> Vec<String> {
            fn walk(entries: &Value, above: &str, into: &mut Vec<String>) {
                for entry in entries.as_array().unwrap() {
                    let path = format!("{above}{}", entry["title"].as_str().unwrap());
                    into.push(path.clone());
                    walk(&entry["children"], &format!("{path}/"), into);
                }
            }
            let tree = self.call(who, "get_tree", json!({"area_id": area_id})).unwrap();
            let mut titles = Vec::new();
            walk(&tree["entries"], "", &mut titles);
            titles
        }

        fn trash_titles(&self, who: &Principal, area_id: &str) -> Vec<String> {
            let trash = self.call(who, "get_trash", json!({"area_id": area_id})).unwrap();
            trash["entries"].as_array().unwrap().iter().map(|entry| entry["title"].as_str().unwrap().to_string()).collect()
        }

        /// Saves the open Pages and brings search up to date with them.
        fn indexed(&self) {
            self.core.save_changed_pages().unwrap();
            self.core.catch_up_search().unwrap();
        }

        /// What reactivating Grace will do; nothing reactivates a Member yet.
        fn reactivate_grace(&self) {
            self.core
                .db()
                .execute("UPDATE members SET deactivated_at = NULL WHERE id = ?1", [id_of(&self.grace)])
                .unwrap();
        }
    }

    /// Ada is Workspace Admin and has made the Area "Archive"; Grace has
    /// written in her Personal Area: a Page with a Page beneath it, a Folder
    /// with a Page in it, and a Page she moved to the Trash.
    fn world() -> World {
        let core = fresh();
        let catalogue = catalogue();
        let ada = member(&core, "Ada", true);
        let grace = member(&core, "Grace", false);
        let personal = personal_area(&core, &grace);
        let mut world = World { core, catalogue, ada, grace, personal, archive: String::new() };
        let archive = world.call(&world.ada, "create_area", json!({"name": "Archive"})).unwrap();
        world.archive = archive["id"].as_str().unwrap().to_string();

        let grace = world.grace.clone();
        let personal = world.personal.clone();
        let ideas = world.create(&grace, "create_page", &personal, None, "Ideas");
        world.call(&grace, "replace_page", json!({"page_id": ideas, "markdown": "Salary thoughts nobody else may read.\n"})).unwrap();
        world.create(&grace, "create_page", &personal, Some(&ideas), "Half-baked");
        let letters = world.create(&grace, "create_folder", &personal, None, "Letters");
        world.create(&grace, "create_page", &personal, Some(&letters), "Letter");
        let old = world.create(&grace, "create_page", &personal, None, "Old");
        world.call(&grace, "move_to_trash", json!({"id": old})).unwrap();
        world
    }

    #[test]
    fn a_workspace_admin_sees_that_a_deactivated_members_personal_area_holds_content_but_not_what() {
        let world = world();
        let ken = member(&world.core, "Ken", false);
        assert_eq!(world.graces_entry()["personal_area_to_hand_over"], false, "Grace is still active");

        let deactivated = world.deactivate_grace();
        assert_eq!(deactivated["personal_area_to_hand_over"], true);
        world.call(&world.ada, "deactivate_member", json!({"id": id_of(&ken)})).unwrap();

        assert_eq!(world.graces_entry()["personal_area_to_hand_over"], true);
        let list = world.call(&world.ada, "list_members", json!({})).unwrap();
        let kens = list["members"].as_array().unwrap().iter().find(|entry| entry["name"] == "Ken").unwrap();
        assert_eq!(kens["personal_area_to_hand_over"], false, "Ken wrote nothing");
        let said = list.to_string();
        for title in ["Ideas", "Half-baked", "Letters", "Letter", "Old", "Salary"] {
            assert!(!said.contains(title), "the list tells {title}");
        }
        for (operation, input) in [
            ("get_area", json!({"id": world.personal})),
            ("get_tree", json!({"area_id": world.personal})),
            ("get_trash", json!({"area_id": world.personal})),
        ] {
            let hidden = world.call(&world.ada, operation, input).unwrap_err();
            assert_eq!(hidden.kind(), "not_found", "{operation}");
        }
        world.indexed();
        let found = world.call(&world.ada, "search", json!({"query": "salary"})).unwrap();
        assert_eq!(found["results"], json!([]));
    }

    #[test]
    fn a_workspace_admin_moves_everything_into_a_new_folder_named_after_the_member_in_the_area_they_choose() {
        let world = world();
        let ada = world.ada.clone();
        world.create(&ada, "create_page", &world.archive, None, "Already there");
        world.deactivate_grace();

        let handed = world.hand_over(&ada, &world.archive).unwrap();
        assert_eq!(handed["title"], "Grace");
        assert_eq!(handed["area"]["id"], world.archive.as_str());

        assert_eq!(
            world.titles(&ada, &world.archive),
            ["Already there", "Grace", "Grace/Ideas", "Grace/Ideas/Half-baked", "Grace/Letters", "Grace/Letters/Letter"]
        );
        assert_eq!(world.trash_titles(&ada, &world.archive), ["Old"]);
        let folder = world.call(&ada, "get_tree", json!({"area_id": world.archive})).unwrap()["entries"][1].clone();
        assert_eq!(folder["id"], handed["folder_id"]);
        assert_eq!(folder["kind"], "folder");
        let markdown = world.call(&ada, "get_page_markdown", json!({"page_id": folder["children"][0]["id"]})).unwrap();
        assert!(markdown.to_string().contains("Salary thoughts"), "{markdown}");
        assert_eq!(world.graces_entry()["personal_area_to_hand_over"], false, "nothing is left to hand over");
    }

    #[test]
    fn after_the_handover_access_follows_the_target_area() {
        let world = world();
        let ada = world.ada.clone();
        let reader = member(&world.core, "Ken", false);
        let outsider = member(&world.core, "Linus", false);
        give_role(&world.core, &world.archive, &reader, Role::Read);
        world.deactivate_grace();

        let handed = world.hand_over(&ada, &world.archive).unwrap();

        let ideas = world.call(&ada, "get_tree", json!({"area_id": world.archive})).unwrap()["entries"][0]["children"][0]["id"].clone();
        assert!(world.call(&reader, "get_page", json!({"id": ideas})).is_ok());
        let refused = world.call(&reader, "rename_page", json!({"id": ideas, "title": "Mine"})).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
        assert_eq!(world.call(&outsider, "get_page", json!({"id": ideas})).unwrap_err().kind(), "not_found");
        world.indexed();
        let found = world.call(&reader, "search", json!({"query": "salary"})).unwrap();
        assert_eq!(found["results"][0]["title"], "Ideas", "{found}");
        assert_eq!(world.call(&outsider, "search", json!({"query": "salary"})).unwrap()["results"], json!([]));
        // Ada can give others a Role on the Folder as on anything in her Area.
        let grant = json!({"area_id": world.archive, "entry_id": handed["folder_id"], "holder": {"kind": "member", "member_id": id_of(&outsider)}, "role": "read"});
        world.call(&ada, "break_inheritance", json!({"entry_id": handed["folder_id"]})).unwrap();
        world.call(&ada, "set_grant", grant).unwrap();
        assert!(world.call(&outsider, "get_page", json!({"id": ideas})).is_ok());
    }

    #[test]
    fn the_handover_is_refused_for_an_active_member() {
        let world = world();

        let refused = world.hand_over(&world.ada, &world.archive).unwrap_err();

        assert_eq!(refused.kind(), "conflict");
        assert_eq!(world.titles(&world.ada, &world.archive), Vec::<String>::new());
        assert_eq!(world.titles(&world.grace, &world.personal), ["Ideas", "Ideas/Half-baked", "Letters", "Letters/Letter"]);
    }

    #[test]
    fn single_pages_cannot_be_picked_it_is_all_or_nothing() {
        let world = world();
        let grace = world.grace.clone();
        let letter = world.titles(&grace, &world.personal);
        assert_eq!(letter[3], "Letters/Letter");
        let tree = world.call(&grace, "get_tree", json!({"area_id": world.personal})).unwrap();
        let letter = tree["entries"][1]["children"][0]["id"].clone();
        world.deactivate_grace();

        // Moving one Page out is no way round it: the Workspace Admin does not reach it.
        let picked = world.call(&world.ada, "move_entry", json!({"id": letter, "area_id": world.archive})).unwrap_err();
        assert_eq!(picked.kind(), "not_found");
        // Whatever else is sent along, the handover takes everything.
        let input = json!({"member_id": id_of(&grace), "area_id": world.archive, "page_id": letter, "ids": [letter]});
        world.call(&world.ada, "hand_over_personal_area", input).unwrap();
        assert_eq!(world.titles(&world.ada, &world.archive).len(), 5);
        let again = world.hand_over(&world.ada, &world.archive).unwrap_err();
        assert_eq!(again.kind(), "conflict", "nothing is left to hand over");
    }

    #[test]
    fn reactivating_the_member_afterwards_gives_them_an_empty_personal_area() {
        let world = world();
        world.deactivate_grace();
        world.hand_over(&world.ada, &world.archive).unwrap();

        world.reactivate_grace();

        assert_eq!(personal_area(&world.core, &world.grace), world.personal, "the same Personal Area");
        assert_eq!(world.titles(&world.grace, &world.personal), Vec::<String>::new());
        assert_eq!(world.trash_titles(&world.grace, &world.personal), Vec::<String>::new());
        assert_eq!(world.call(&world.grace, "get_tree", json!({"area_id": world.archive})).unwrap_err().kind(), "not_found");
    }

    #[test]
    fn only_a_workspace_admin_hands_over_and_only_to_an_ordinary_area_they_reach() {
        let world = world();
        let ken = member(&world.core, "Ken", false);
        give_role(&world.core, &world.archive, &ken, Role::Admin);
        world.deactivate_grace();

        assert_eq!(world.hand_over(&ken, &world.archive).unwrap_err().kind(), "not_permitted");
        let own = personal_area(&world.core, &world.ada);
        assert_eq!(world.hand_over(&world.ada, &own).unwrap_err().kind(), "not_permitted");
        assert_eq!(world.hand_over(&world.ada, &world.personal).unwrap_err().kind(), "not_found");
        assert_eq!(world.hand_over(&world.ada, "no-such-area").unwrap_err().kind(), "not_found");
        let nobody = json!({"member_id": "no-such-member", "area_id": world.archive});
        assert_eq!(world.call(&world.ada, "hand_over_personal_area", nobody).unwrap_err().kind(), "not_found");
        let gus = guest(&world.core, "Gus");
        world.call(&world.ada, "deactivate_member", json!({"id": id_of(&gus)})).unwrap();
        let no_area = json!({"member_id": id_of(&gus), "area_id": world.archive});
        assert_eq!(world.call(&world.ada, "hand_over_personal_area", no_area).unwrap_err().kind(), "conflict");
        assert_eq!(world.titles(&world.ada, &world.archive), Vec::<String>::new());
    }
}
