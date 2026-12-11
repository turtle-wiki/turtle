//! Every operation of the catalogue, called by someone holding each Role on
//! an Area. A new operation fails this test until it has a row here.

use super::permissions::Role;
use super::testing::{fresh, give_role, guest, member, personal_area};
use super::{catalogue, Principal};
use serde_json::{json, Value};

/// Who calls: an Area Admin, Write or Read, a Member without a Role, a
/// Workspace Admin without a Grant, nobody signed in, to a Turtle that is
/// not public and to a Public Turtle, and a Guest with Write, the most a
/// Guest can hold.
const COLUMNS: [&str; 8] =
    ["Admin", "Write", "Read", "no Role", "Workspace Admin", "anonymous", "anonymous, public", "Guest with Write"];

/// What exists before each call. Every call gets a fresh one. The Page has
/// one Version.
struct Fixture {
    area_id: String,
    page_id: String,
    folder_id: String,
    /// A Page in the Trash.
    trashed_id: String,
    /// A Member with Read, the subject of Member and Grant operations.
    ken_id: String,
    /// A Guest with Read, the subject of turning a Guest into a Member.
    gus_id: String,
    /// A standalone Agent without a Role, the subject of Agent operations.
    agent_id: String,
    /// An Attachment of the Page.
    attachment_id: String,
    /// A Group with Ken in it, holding no Grant.
    group_id: String,
    /// A Thread on the Page, started by Grace with a Comment of hers.
    thread_id: String,
    comment_id: String,
}

/// The outcome expected from each column: "ok" or the kind of error.
type Row = (&'static str, fn(&Fixture) -> Value, [&'static str; 8]);

const OK: &str = "ok";
const HIDDEN: &str = "not_found";
const REFUSED: &str = "not_permitted";
const INVALID: &str = "invalid_input";

/// The values of a PDF Style called `name`, with `extra` fields added.
fn pdf_style(name: &str, extra: Value) -> Value {
    let mut values = json!({
        "name": name, "text_color": "#23252b", "heading_color": "#17181c", "accent_color": "#2f5f8a",
        "body_font": "Inter", "heading_font": "Inter", "code_font": "JetBrains Mono",
        "body_size": 9.6, "h1_size": 26, "h2_size": 13.5, "h3_size": 11,
        "cover": true, "toc": true, "toc_depth": 2, "language": "en",
    });
    values.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    values
}

fn table() -> Vec<Row> {
    vec![
        ("get_session", |_| json!({}), [OK, OK, OK, OK, OK, OK, OK, OK]),
        (
            "create_first_account",
            |_| json!({"name": "Eve", "email": "eve@example.org", "password": "long enough password"}),
            ["conflict", "conflict", "conflict", "conflict", "conflict", "conflict", "conflict", "conflict"],
        ),
        ("sign_in", |_| json!({"email": "nobody@example.org", "password": "long enough password"}), [REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED]),
        ("sign_out", |_| json!({}), [OK, OK, OK, OK, OK, OK, OK, OK]),
        ("set_language", |_| json!({"language": "de"}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        ("set_comment_mails", |_| json!({"comment_mails": false}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        // The test Members and Guest have no password.
        (
            "change_password",
            |_| json!({"current_password": "long enough password", "new_password": "another long password"}),
            [REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED],
        ),
        ("invite_member", |_| json!({"email": "new@example.org"}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        (
            "accept_invitation",
            |_| json!({"secret": "made-up", "name": "Eve", "password": "long enough password"}),
            [REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED],
        ),
        ("list_members", |_| json!({}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("deactivate_member", |f| json!({"id": f.ken_id}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        (
            "set_workspace_admin",
            |f| json!({"id": f.ken_id, "workspace_admin": true}),
            [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED],
        ),
        // Ken is active, so his Personal Area is not handed over.
        (
            "hand_over_personal_area",
            |f| json!({"member_id": f.ken_id, "area_id": f.area_id}),
            [REFUSED, REFUSED, REFUSED, HIDDEN, "conflict", REFUSED, REFUSED, REFUSED],
        ),
        ("make_member", |f| json!({"id": f.gus_id}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("create_password_reset", |f| json!({"id": f.ken_id}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        // Turtle here sends no mail, so nobody can ask for a reset link.
        ("request_password_reset", |_| json!({"email": "member-ken@example.org"}), [REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED]),
        ("reset_password", |_| json!({"secret": "made-up", "password": "long enough password"}), [REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED, REFUSED]),
        ("get_profile", |f| json!({"id": f.ken_id}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        ("list_profiles", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        ("get_mentioned_people", |f| json!({"person_ids": [f.ken_id]}), [OK, OK, OK, OK, OK, REFUSED, OK, OK]),
        // A PNG of one green pixel.
        (
            "set_profile_picture",
            |_| json!({"content": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC"}),
            [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK],
        ),
        ("remove_profile_picture", |f| json!({"id": f.ken_id}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        // Ken has no picture.
        ("read_profile_picture", |f| json!({"id": f.ken_id}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        ("list_groups", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        // A Guest sees no Group.
        ("get_group", |f| json!({"id": f.group_id}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, HIDDEN]),
        ("create_group", |_| json!({"name": "Design"}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("rename_group", |f| json!({"id": f.group_id, "name": "Design"}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("delete_group", |f| json!({"id": f.group_id}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        (
            "add_group_member",
            |f| json!({"group_id": f.group_id, "member_id": f.ken_id}),
            [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED],
        ),
        (
            "remove_group_member",
            |f| json!({"group_id": f.group_id, "member_id": f.ken_id}),
            [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED],
        ),
        // No Identity Provider sends groups here, so a Group cannot be tied; ops::identity_provider tests tying.
        (
            "tie_group",
            |f| json!({"id": f.group_id, "provider_group": "platform-team"}),
            [REFUSED, REFUSED, REFUSED, REFUSED, "conflict", REFUSED, REFUSED, REFUSED],
        ),
        ("create_agent", |_| json!({"name": "Reviewer"}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("list_agents", |_| json!({}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("rename_agent", |f| json!({"id": f.agent_id, "name": "Proofreader"}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("deactivate_agent", |f| json!({"id": f.agent_id}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("create_area", |_| json!({"name": "Sales"}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, REFUSED]),
        ("get_area", |f| json!({"id": f.area_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, OK, OK]),
        ("list_areas", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, OK, OK]),
        ("rename_area", |f| json!({"id": f.area_id, "name": "Renamed"}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        ("set_area_mark", |f| json!({"area_id": f.area_id, "icon": "rocket", "color": "blue"}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        ("create_page", |f| json!({"area_id": f.area_id, "title": "New"}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("create_folder", |f| json!({"area_id": f.area_id, "title": "New"}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("rename_page", |f| json!({"id": f.page_id, "title": "Renamed"}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("rename_folder", |f| json!({"id": f.folder_id, "title": "Renamed"}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        (
            "move_entry",
            |f| json!({"id": f.page_id, "area_id": f.area_id, "before_id": f.folder_id}),
            [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK],
        ),
        ("move_to_trash", |f| json!({"id": f.page_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("get_trash", |f| json!({"area_id": f.area_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("restore_from_trash", |f| json!({"id": f.trashed_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("delete_from_trash", |f| json!({"id": f.trashed_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("delete_area", |f| json!({"id": f.area_id}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        ("list_deleted_areas", |_| json!({}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        // The Area is not deleted.
        ("restore_area", |f| json!({"id": f.area_id}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        // Written into the Area, a Quick Note takes the Write Role there, as any new Page does.
        ("create_quick_note", |f| json!({"title": "Idea", "area_id": f.area_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        ("list_quick_notes", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        ("list_recent_pages", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        ("get_page", |f| json!({"id": f.page_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, OK, OK]),
        ("get_tree", |f| json!({"area_id": f.area_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, OK, OK]),
        ("search", |f| json!({"query": "notes", "area_id": f.area_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, OK, OK]),
        ("list_grants", |f| json!({"area_id": f.area_id}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        (
            "set_grant",
            |f| json!({"area_id": f.area_id, "holder": {"kind": "member", "member_id": f.ken_id}, "role": "write"}),
            [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED],
        ),
        (
            "remove_grant",
            |f| json!({"area_id": f.area_id, "holder": {"kind": "member", "member_id": f.ken_id}}),
            [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED],
        ),
        (
            "invite_guest",
            |f| json!({"area_id": f.area_id, "email": "new@example.org", "role": "write"}),
            [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED],
        ),
        // No invitation has been sent, so there is none to withdraw.
        (
            "withdraw_guest_invitation",
            |f| json!({"area_id": f.area_id, "invitation_id": "made-up"}),
            [HIDDEN, REFUSED, REFUSED, HIDDEN, HIDDEN, REFUSED, REFUSED, REFUSED],
        ),
        ("break_inheritance", |f| json!({"entry_id": f.folder_id}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        // The Folder inherits, so there is nothing to restore.
        ("restore_inheritance", |f| json!({"entry_id": f.folder_id}), ["conflict", REFUSED, REFUSED, HIDDEN, "conflict", REFUSED, REFUSED, REFUSED]),
        ("create_token", |f| json!({"name": "Agent", "area_ids": [f.area_id]}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("list_tokens", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        ("revoke_token", |_| json!({"id": "made-up"}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        ("list_members_tokens", |_| json!({}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("describe_connecting", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        ("set_connecting_ai", |_| json!({"on": true}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("list_backup_targets", |_| json!({}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        (
            "set_git_backup_target",
            |_| json!({"address": "https://github.com/team/wiki-backup.git"}),
            [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED],
        ),
        // No Backup Target is set up, so a Workspace Admin finds none.
        ("remove_backup_target", |_| json!({"id": "made-up"}), [REFUSED, REFUSED, REFUSED, REFUSED, HIDDEN, REFUSED, REFUSED, REFUSED]),
        ("back_up_now", |_| json!({"id": "made-up"}), [REFUSED, REFUSED, REFUSED, REFUSED, HIDDEN, REFUSED, REFUSED, REFUSED]),
        // This Turtle offers no OAuth, so no connection request exists.
        ("describe_connection_request", |_| json!({"client_id": "made-up"}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        ("answer_connection_request", |_| json!({"client_id": "made-up", "allow": true}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        ("list_versions", |f| json!({"page_id": f.page_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("get_version", |f| json!({"page_id": f.page_id, "number": 1}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        (
            "compare_versions",
            |f| json!({"page_id": f.page_id, "from": 1, "to": 1}),
            [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK],
        ),
        ("restore_version", |f| json!({"page_id": f.page_id, "number": 1}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("list_tags", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, OK, OK]),
        ("add_tag", |f| json!({"page_id": f.page_id, "tag": "Runbook"}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("remove_tag", |f| json!({"page_id": f.page_id, "tag": "Runbook"}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("list_templates", |f| json!({"area_id": f.area_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("set_template", |f| json!({"page_id": f.page_id, "template": "area"}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("duplicate_page", |f| json!({"page_id": f.page_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("set_default_template", |f| json!({"area_id": f.area_id}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        ("list_comments", |f| json!({"page_id": f.page_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        (
            "add_comment",
            |f| json!({"page_id": f.page_id, "text": "Agreed.", "thread_id": f.thread_id}),
            [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK],
        ),
        // Grace started the Thread; the Write Role resolves anyone's.
        ("resolve_thread", |f| json!({"page_id": f.page_id, "thread_id": f.thread_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("reopen_thread", |f| json!({"page_id": f.page_id, "thread_id": f.thread_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        // Grace wrote the Comment; the Admin Role deletes anyone's.
        (
            "delete_comment",
            |f| json!({"page_id": f.page_id, "comment_id": f.comment_id}),
            [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED],
        ),
        // Grace wrote the Comment; no Role lets anyone else edit it.
        (
            "edit_comment",
            |f| json!({"page_id": f.page_id, "comment_id": f.comment_id, "text": "Agreed, mostly."}),
            [REFUSED, REFUSED, REFUSED, HIDDEN, REFUSED, REFUSED, REFUSED, REFUSED],
        ),
        ("list_waiting_threads", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        // "hello" in base64.
        ("attach_file", |f| json!({"page_id": f.page_id, "name": "a.txt", "content": "aGVsbG8="}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("list_attachments", |f| json!({"id": f.page_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, OK, OK]),
        ("read_attachment", |f| json!({"id": f.attachment_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, OK, OK]),
        ("remove_attachment", |f| json!({"id": f.attachment_id}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        // It leaves out the Pages the caller cannot read instead of failing; ops::links tests which.
        ("get_page_titles", |_| json!({"page_ids": ["made-up"]}), [OK, OK, OK, OK, OK, REFUSED, OK, OK]),
        ("get_page_markdown", |f| json!({"page_id": f.page_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("list_backlinks", |f| json!({"page_id": f.page_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, OK, OK]),
        ("export", |f| json!({"area_id": f.area_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        // An empty ZIP: what is checked is who may import, not what.
        ("import", |f| json!({"area_id": f.area_id, "content": "UEsFBgAAAAAAAAAAAAAAAAAAAAAAAA=="}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("list_imports", |f| json!({"area_id": f.area_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        // ops::import::record tests who may undo an import that exists.
        ("undo_import", |_| json!({"import_id": "made-up"}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        // An empty ZIP is no export: who may import is checked before what.
        ("check_confluence_import", |_| json!({"content": "UEsFBgAAAAAAAAAAAAAAAAAAAAAAAA=="}), [INVALID, INVALID, INVALID, INVALID, INVALID, REFUSED, REFUSED, INVALID]),
        (
            "import_confluence",
            |f| json!({"area_id": f.area_id, "content": "UEsFBgAAAAAAAAAAAAAAAAAAAAAAAA=="}),
            [INVALID, INVALID, REFUSED, HIDDEN, INVALID, REFUSED, REFUSED, INVALID],
        ),
        // An empty ZIP: what is checked is who may start an import, not how it ends.
        ("start_import", |f| json!({"area_id": f.area_id, "content": "UEsFBgAAAAAAAAAAAAAAAAAAAAAAAA=="}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        (
            "start_import_confluence",
            |f| json!({"area_id": f.area_id, "content": "UEsFBgAAAAAAAAAAAAAAAAAAAAAAAA=="}),
            [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK],
        ),
        // Nobody has started an import, so there is none to follow.
        ("get_import_progress", |_| json!({"import_id": "made-up"}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        ("export_pdf", |f| json!({"area_id": f.area_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, OK, OK]),
        // Every Workspace has the PDF Style "standard", its default.
        ("list_pdf_styles", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        ("create_pdf_style", |_| pdf_style("Handout", json!({})), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        (
            "update_pdf_style",
            |_| pdf_style("Plain", json!({"id": "standard"})),
            [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED],
        ),
        ("set_default_pdf_style", |_| json!({"id": "standard"}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("delete_pdf_style", |_| json!({"id": "standard"}), [REFUSED, REFUSED, REFUSED, REFUSED, "conflict", REFUSED, REFUSED, REFUSED]),
        (
            "set_pdf_style_logo",
            // A PNG of one pixel.
            |_| json!({"pdf_style_id": "standard", "file_name": "logo.png", "content": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="}),
            [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED],
        ),
        ("remove_pdf_style_logo", |_| json!({"pdf_style_id": "standard"}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("list_fonts", |_| json!({}), [OK, OK, OK, OK, OK, REFUSED, REFUSED, OK]),
        // A Workspace Admin learns that a file of no bytes is no font.
        (
            "upload_font",
            |_| json!({"file_name": "Corporate.ttf", "content": ""}),
            [REFUSED, REFUSED, REFUSED, REFUSED, "invalid_input", REFUSED, REFUSED, REFUSED],
        ),
        ("delete_font", |_| json!({"font_id": "made-up"}), [REFUSED, REFUSED, REFUSED, REFUSED, HIDDEN, REFUSED, REFUSED, REFUSED]),
        ("create_share_link", |f| json!({"area_id": f.area_id}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        ("describe_sharing", |f| json!({"area_id": f.area_id, "entry_id": f.folder_id}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        ("list_share_links", |f| json!({"area_id": f.area_id}), [OK, REFUSED, REFUSED, HIDDEN, OK, REFUSED, REFUSED, REFUSED]),
        // ops::share_links tests who may change and revoke a Share Link that exists.
        ("change_share_link", |_| json!({"id": "made-up"}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        ("revoke_share_link", |_| json!({"id": "made-up"}), [HIDDEN, HIDDEN, HIDDEN, HIDDEN, HIDDEN, REFUSED, REFUSED, HIDDEN]),
        ("set_share_links", |_| json!({"on": true}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("get_share_links_switch", |_| json!({}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("get_sign_in_settings", |_| json!({}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("set_allowed_email_domains", |_| json!({"domains": ["example.org"]}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        // Turning it off needs a session started through the Identity Provider; ops::identity_provider tests that.
        ("set_member_password_sign_in", |_| json!({"on": true}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("set_tokens_need_sign_in", |_| json!({}), [REFUSED, REFUSED, REFUSED, REFUSED, OK, REFUSED, REFUSED, REFUSED]),
        ("replace_page", |f| json!({"page_id": f.page_id, "markdown": "New."}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        ("append_to_page", |f| json!({"page_id": f.page_id, "markdown": "More."}), [OK, OK, REFUSED, HIDDEN, OK, REFUSED, REFUSED, OK]),
        // Listing the matches: someone with Read sees what they could not change. ops::replace tests replacing.
        ("replace_in_pages", |f| json!({"find": "notes", "area_id": f.area_id}), [OK, OK, OK, HIDDEN, OK, REFUSED, REFUSED, OK]),
        // The Page has no headings, so those who may change it learn that.
        (
            "replace_section",
            |f| json!({"page_id": f.page_id, "heading": "Plan", "markdown": "# Plan"}),
            ["invalid_input", "invalid_input", REFUSED, HIDDEN, "invalid_input", REFUSED, REFUSED, "invalid_input"],
        ),
    ]
}

/// The Group "Platform" with this Member in it.
fn with_group(core: &super::Core, member_id: &str) {
    let db = core.db();
    db.execute("INSERT INTO groups (id, name, created_at) VALUES ('group-platform', 'Platform', 0)", []).unwrap();
    db.execute("INSERT INTO group_members (group_id, member_id) VALUES ('group-platform', ?1)", [member_id]).unwrap();
}

/// The fixture with a Thread Grace started on its Page.
fn with_comment(catalogue: &super::Catalogue, core: &super::Core, grace: &Principal, fixture: Fixture) -> Fixture {
    let thread = catalogue
        .call(core, grace, "add_comment", json!({"page_id": fixture.page_id, "text": "Check the hosts."}))
        .unwrap()
        .output;
    Fixture {
        thread_id: thread["id"].as_str().unwrap().to_string(),
        comment_id: thread["comments"][0]["id"].as_str().unwrap().to_string(),
        ..fixture
    }
}

/// What exists before each call, written by Grace, who is Admin of the Area,
/// with Ken, a Member, and Gus, a Guest, given Read on it.
fn written(core: &super::testing::TestCore, catalogue: &super::Catalogue) -> (Principal, Fixture) {
    let grace = member(core, "Grace", false);
    let ken = member(core, "Ken", false);
    let area = catalogue.call(core, &grace, "create_area", json!({"name": "Engineering"})).unwrap().output;
    let area_id = area["id"].as_str().unwrap().to_string();
    let entry = |operation, title| {
        let created = catalogue
            .call(core, &grace, operation, json!({"area_id": area_id, "title": title}))
            .unwrap()
            .output;
        created["id"].as_str().unwrap().to_string()
    };
    let fixture = Fixture {
        page_id: entry("create_page", "Notes"),
        folder_id: entry("create_folder", "Drafts"),
        trashed_id: {
            let id = entry("create_page", "Old");
            catalogue.call(core, &grace, "move_to_trash", json!({"id": id})).unwrap();
            id
        },
        area_id: area_id.clone(),
        ken_id: match &ken {
            Principal::Member { id, .. } => id.clone(),
            _ => unreachable!(),
        },
        gus_id: match guest(core, "Gus") {
            Principal::Member { id, .. } => id,
            _ => unreachable!(),
        },
        agent_id: "agent-archivist".into(),
        attachment_id: String::new(),
        group_id: "group-platform".into(),
        thread_id: String::new(),
        comment_id: String::new(),
    };
    core.db()
        .execute("INSERT INTO agents (id, name, created_at) VALUES ('agent-archivist', 'Archivist', 0)", [])
        .unwrap();
    with_group(core, &fixture.ken_id);
    let attached = catalogue
        .call(core, &grace, "attach_file", json!({"page_id": fixture.page_id, "name": "b.txt", "content": ""}))
        .unwrap()
        .output;
    let fixture = Fixture { attachment_id: attached["id"].as_str().unwrap().to_string(), ..fixture };
    let fixture = with_comment(catalogue, core, &grace, fixture);
    let page = core.live().open(&fixture.page_id).unwrap();
    core.live().connected(&page);
    let Principal::Member { id: grace_id, .. } = &grace else { unreachable!() };
    core.live().write(&page, &crate::markdown::from_markdown("Notes for the team."), &crate::live::Author::member(grace_id));
    core.live().disconnected(&page).unwrap();
    give_role(core, &area_id, &ken, Role::Read);
    let gus = Principal::Member { id: fixture.gus_id.clone(), workspace_admin: false, session: None, token: None };
    give_role(core, &area_id, &gus, Role::Read);
    (grace, fixture)
}

#[test]
fn every_operation_respects_the_role_of_its_caller() {
    let catalogue = catalogue();
    let table = table();

    let mut listed: Vec<_> = table.iter().map(|(name, _, _)| *name).collect();
    let mut known: Vec<_> = catalogue.operations().iter().map(|op| op.name).collect();
    listed.sort_unstable();
    known.sort_unstable();
    assert_eq!(listed, known, "every operation needs exactly one row");

    for (name, input, expected) in table {
        for (column, expected) in COLUMNS.into_iter().zip(expected) {
            let mut core = fresh();
            core.core.set_public(column == "anonymous, public");
            let (_, fixture) = written(&core, &catalogue);
            let area_id = fixture.area_id.clone();
            let caller = match column {
                "anonymous" => Principal::Anonymous,
                "anonymous, public" => Principal::PublicReader,
                "Guest with Write" => guest(&core, "Caller"),
                _ => member(&core, "Caller", column == "Workspace Admin"),
            };
            let role = match column {
                "Admin" => Some(Role::Admin),
                "Write" | "Guest with Write" => Some(Role::Write),
                "Read" => Some(Role::Read),
                _ => None,
            };
            if let Some(role) = role {
                give_role(&core, &area_id, &caller, role);
            }

            let outcome = match catalogue.call(&core, &caller, name, input(&fixture)) {
                Ok(_) => OK,
                Err(error) => error.kind(),
            };
            assert_eq!(outcome, expected, "{name} called with {column}");
        }
    }
}

/// What a Personal Area's own Member cannot do there, though they are its Admin.
const NEVER_IN_A_PERSONAL_AREA: [&str; 13] = [
    "rename_area",
    "set_area_mark",
    "list_grants",
    "set_grant",
    "remove_grant",
    "delete_area",
    "break_inheritance",
    "restore_inheritance",
    "invite_guest",
    "withdraw_guest_invitation",
    "create_share_link",
    "describe_sharing",
    "list_share_links",
];

#[test]
fn a_personal_area_answers_to_its_member_alone() {
    let catalogue = catalogue();
    for (name, input, by_role) in table() {
        for caller_is in ["its Member", "another Member", "Workspace Admin", "nobody, in a Public Turtle"] {
            let mut core = fresh();
            core.core.set_public(true);
            let grace = member(&core, "Grace", false);
            let ken = member(&core, "Ken", false);
            let area_id = personal_area(&core, &grace);
            let entry = |operation, title| {
                let created = catalogue
                    .call(&core, &grace, operation, json!({"area_id": area_id, "title": title}))
                    .unwrap()
                    .output;
                created["id"].as_str().unwrap().to_string()
            };
            let fixture = Fixture {
                page_id: entry("create_page", "Notes"),
                folder_id: entry("create_folder", "Drafts"),
                trashed_id: {
                    let id = entry("create_page", "Old");
                    catalogue.call(&core, &grace, "move_to_trash", json!({"id": id})).unwrap();
                    id
                },
                area_id: area_id.clone(),
                ken_id: match &ken {
                    Principal::Member { id, .. } => id.clone(),
                    _ => unreachable!(),
                },
                gus_id: match guest(&core, "Gus") {
                    Principal::Member { id, .. } => id,
                    _ => unreachable!(),
                },
                agent_id: "agent-archivist".into(),
                attachment_id: String::new(),
                group_id: "group-platform".into(),
                thread_id: String::new(),
                comment_id: String::new(),
            };
            core.db()
                .execute("INSERT INTO agents (id, name, created_at) VALUES ('agent-archivist', 'Archivist', 0)", [])
                .unwrap();
            with_group(&core, &fixture.ken_id);
            let attached = catalogue
                .call(&core, &grace, "attach_file", json!({"page_id": fixture.page_id, "name": "b.txt", "content": ""}))
                .unwrap()
                .output;
            let fixture = Fixture { attachment_id: attached["id"].as_str().unwrap().to_string(), ..fixture };
            let fixture = with_comment(&catalogue, &core, &grace, fixture);
            core.db()
                .execute("INSERT INTO versions (page_id, number, markdown, recorded_at) VALUES (?1, 1, 'Notes.', 0)", [&fixture.page_id])
                .unwrap();
            let caller = match caller_is {
                "its Member" => grace.clone(),
                "another Member" => member(&core, "Linus", false),
                "Workspace Admin" => member(&core, "Ada", true),
                _ => Principal::PublicReader,
            };

            let input = input(&fixture);
            let text = input.to_string();
            let addresses_it = [&fixture.area_id, &fixture.page_id, &fixture.folder_id, &fixture.trashed_id, &fixture.attachment_id].iter().any(|id| text.contains(id.as_str()));
            let expected = match (caller_is, addresses_it) {
                ("its Member", true) if NEVER_IN_A_PERSONAL_AREA.contains(&name) => REFUSED,
                // Its Member wrote the Comment, which is what lets them edit it, not their Role.
                ("its Member", true) if name == "edit_comment" => OK,
                ("its Member", true) => by_role[0],
                ("its Member" | "another Member", false) => by_role[3],
                ("Workspace Admin", false) => by_role[4],
                // What nobody signed in may not do is refused before anything is looked up.
                ("nobody, in a Public Turtle", _) if by_role[6] == REFUSED => REFUSED,
                ("nobody, in a Public Turtle", false) => by_role[6],
                (_, true) => HIDDEN,
                _ => unreachable!(),
            };
            let outcome = match catalogue.call(&core, &caller, name, input) {
                Ok(_) => OK,
                Err(error) => error.kind(),
            };
            assert_eq!(outcome, expected, "{name} called by {caller_is}");
        }
    }
}

/// Operations someone reading a Public Turtle may call, which reach beyond
/// one Area or Subtree, and so are refused through a Share Link.
const NOT_THROUGH_A_SHARE_LINK: [&str; 2] = ["list_tags", "list_backlinks"];

#[test]
fn through_a_share_link_nobody_does_more_than_read_what_it_shows() {
    let catalogue = catalogue();
    for (name, input, by_role) in table() {
        let core = fresh();
        let (grace, fixture) = written(&core, &catalogue);
        let link = catalogue.call(&core, &grace, "create_share_link", json!({"area_id": fixture.area_id})).unwrap().output;
        let secret = link["address"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
        let super::share_links::Opened::Reading(reader) = super::share_links::open(&core, &secret, |_| None).unwrap() else {
            panic!("the Share Link does not work");
        };

        // Like nobody signed in to a Public Turtle, with the link's Area to read.
        let expected = if NOT_THROUGH_A_SHARE_LINK.contains(&name) { REFUSED } else { by_role[6] };
        let outcome = match catalogue.call(&core, &reader, name, input(&fixture)) {
            Ok(_) => OK,
            Err(error) => error.kind(),
        };
        assert_eq!(outcome, expected, "{name} called through a Share Link");
    }
}
