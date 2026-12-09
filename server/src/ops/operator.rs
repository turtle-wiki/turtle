//! A way back in for whoever runs the server, when no Workspace Admin can
//! sign in: a password reset link, password sign-in for Members turned back
//! on, a Member made Workspace Admin. They are given from the server's
//! command line, as `Principal::Operator`, through the same operations a
//! Workspace Admin uses, so the rules of those hold. None is in the
//! catalogue: nothing reaches them over HTTP or MCP.

use super::identity_provider::{self, PasswordSignInSwitch};
use super::members::{self, MemberId, SetWorkspaceAdmin};
use super::{Core, OpError, Principal};

/// What a command did.
#[derive(Debug, PartialEq, Eq)]
pub struct Done {
    /// What was done, in a few words for the operator's log. Never holds a
    /// secret, such as the link.
    pub what: String,
    /// The password reset link to pass on, when one was made: the whole
    /// address when the public URL is known, else what goes after it.
    pub link: Option<String>,
}

/// Makes a single-use password reset link for the Member or Guest with this
/// email address. It is never mailed: the command is for when mail does not
/// arrive, so the link is passed on by hand.
pub fn reset_password(core: &Core, email: &str) -> Result<Done, OpError> {
    no_demo(core)?;
    let target = members::member_with_email(&core.db(), email)?;
    let link = members::create_password_reset(core, &Principal::Operator, MemberId { id: target.id })?.output;
    let what = format!("made a password reset link for {}", target.email);
    let Some(address) = link.address else {
        // Only a core that sends mail mails it; the command line's does not.
        let to = link.mailed_to.unwrap_or(target.email);
        return Ok(Done { what: format!("mailed a password reset link to {to}"), link: None });
    };
    let link = match core.public_url() {
        Some(public_url) => format!("{public_url}{address}"),
        None => address,
    };
    Ok(Done { what, link: Some(link) })
}

/// Turns password sign-in for Members on, for when the Identity Provider
/// keeps everyone out.
pub fn allow_password_sign_in(core: &Core) -> Result<Done, OpError> {
    no_demo(core)?;
    // What is stored, not what holds: without an Identity Provider everyone
    // signs in with a password anyway, but a stored "off" would lock them
    // out again once one is set up.
    let was_on = identity_provider::stored_member_password_sign_in(&core.db())?;
    identity_provider::set_member_password_sign_in(core, &Principal::Operator, PasswordSignInSwitch { on: true })?;
    let what = if was_on { "password sign-in for Members was on already" } else { "turned password sign-in for Members on" };
    Ok(Done { what: what.into(), link: None })
}

/// Makes the Member with this email address Workspace Admin, for when the
/// last one is gone.
pub fn make_admin(core: &Core, email: &str) -> Result<Done, OpError> {
    no_demo(core)?;
    let target = members::member_with_email(&core.db(), email)?;
    if target.workspace_admin && target.active {
        return Ok(Done { what: format!("{} was Workspace Admin already", target.email), link: None });
    }
    members::set_workspace_admin(core, &Principal::Operator, SetWorkspaceAdmin { id: target.id, workspace_admin: true })?;
    Ok(Done { what: format!("made {} Workspace Admin", target.email), link: None })
}

/// The line the operator's log keeps of a command: when, which, and what it did.
pub fn log_line(at: i64, command: &str, done: &Done) -> String {
    let date = super::import::record::date_of(at);
    let time = at.rem_euclid(86_400);
    let (hours, minutes, seconds) = (time / 3600, time / 60 % 60, time % 60);
    format!("{date}T{hours:02}:{minutes:02}:{seconds:02}Z {command}: {}", done.what)
}

/// A Demo is reset by its hosting and changed by nobody from the outside.
fn no_demo(core: &Core) -> Result<(), OpError> {
    if core.demo().is_some() {
        return Err(OpError::NotPermitted(
            "This Turtle is a Demo, so its Members and how they sign in are not changed from the server.".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::accounts::{create_first_account, sign_in, Credentials, NewAccount, Nothing};
    use crate::ops::identity_provider::{get_sign_in_settings, ProviderSettings};
    use crate::ops::members::{deactivate_member, list_members, reset_password as use_reset_link, MemberEntry, NewPassword};
    use crate::ops::testing::{fresh, guest, member, TestCore};

    fn id_of(principal: &Principal) -> String {
        let Principal::Member { id, .. } = principal else { panic!("not a Member") };
        id.clone()
    }

    fn entry(core: &Core, email: &str) -> MemberEntry {
        let admin = Principal::Member { id: "nobody".into(), workspace_admin: true, session: None, token: None };
        let list = list_members(core, &admin, Nothing {}).unwrap().output;
        list.members.into_iter().find(|entry| entry.email == email).expect("listed")
    }

    fn with_provider(core: &mut TestCore) {
        core.core.set_identity_provider(Some(ProviderSettings {
            name: "Example ID".into(),
            issuer: "https://id.example.org".into(),
            trust_email_without_verified: false,
            groups_claim: None,
        }));
    }

    fn demo() -> crate::demo::DemoSettings {
        crate::demo::DemoSettings { email: "demo@example.org".into(), password: "demo password".into(), resets_every_hours: None }
    }

    #[test]
    fn a_reset_link_lets_a_member_whose_mail_never_arrives_set_a_new_password() {
        let core = fresh();
        let ada = create_first_account(
            &core,
            &Principal::Anonymous,
            NewAccount { name: "Ada".into(), email: "ada@example.org".into(), password: "forgotten long ago".into() },
        )
        .unwrap();
        let done = reset_password(&core, " Ada@Example.org ").unwrap();
        assert_eq!(done.what, "made a password reset link for ada@example.org");
        let link = done.link.expect("a link to pass on");
        let secret = link.strip_prefix("/reset-password/").expect("the address after the public URL");
        use_reset_link(&core, &Principal::Anonymous, None, NewPassword { secret: secret.into(), password: "remembered at last".into() })
            .unwrap();
        let credentials = Credentials { email: "ada@example.org".into(), password: "remembered at last".into() };
        assert_eq!(sign_in(&core, &Principal::Anonymous, None, credentials).unwrap().output.id, ada.output.id);
    }

    #[test]
    fn a_new_password_set_through_a_link_from_the_server_revokes_the_members_tokens() {
        use crate::ops::tokens::{create_token, principal_for_token, NewToken};
        let core = fresh();
        let ada = member(&core, "Ada", true);
        let by_hand = NewToken { name: "Backup script".into(), read_only: false, area_ids: None, expires_at: None, agent_id: None };
        let token = create_token(&core, &ada, by_hand).unwrap().output.value;

        let link = reset_password(&core, "member-ada@example.org").unwrap().link.unwrap();
        // Making the link ends nothing; setting the password does.
        assert!(principal_for_token(&core, &token).unwrap().is_some());
        let secret = link.strip_prefix("/reset-password/").unwrap();
        use_reset_link(&core, &Principal::Anonymous, None, NewPassword { secret: secret.into(), password: "remembered at last".into() })
            .unwrap();

        assert_eq!(principal_for_token(&core, &token).unwrap(), None);
    }

    #[test]
    fn a_reset_link_is_a_whole_address_when_the_public_url_is_known() {
        let mut core = fresh();
        core.core.set_public_url(Some(crate::public_url::PublicUrl::parse("https://wiki.example.org").unwrap()));
        guest(&core, "Gus");
        let link = reset_password(&core, "guest-gus@example.org").unwrap().link.unwrap();
        assert!(link.starts_with("https://wiki.example.org/reset-password/"), "{link}");
    }

    #[test]
    fn no_reset_link_for_an_unknown_address_or_a_deactivated_member() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        let grace = member(&core, "Grace", false);
        deactivate_member(&core, &admin, MemberId { id: id_of(&grace) }).unwrap();
        let unknown = reset_password(&core, "eve@example.org").unwrap_err();
        assert_eq!((unknown.kind(), unknown.message()), ("not_found", "No Member or Guest has the email address eve@example.org."));
        let deactivated = reset_password(&core, "member-grace@example.org").unwrap_err();
        assert_eq!(deactivated.message(), "A deactivated Member cannot sign in, so their password cannot be reset.");
        assert_eq!(reset_password(&core, "not an address").unwrap_err().kind(), "invalid_input");
    }

    #[test]
    fn no_reset_link_for_a_member_while_members_sign_in_through_the_provider_only() {
        let mut core = fresh();
        with_provider(&mut core);
        member(&core, "Ada", true);
        guest(&core, "Gus");
        core.db().execute("UPDATE workspace_settings SET member_password_sign_in = 0", []).unwrap();
        let refused = reset_password(&core, "member-ada@example.org").unwrap_err();
        assert_eq!(refused.message(), "Members sign in with Example ID here, not with a password.");
        assert!(reset_password(&core, "guest-gus@example.org").unwrap().link.is_some(), "a Guest signs in with a password still");

        allow_password_sign_in(&core).unwrap();
        assert!(reset_password(&core, "member-ada@example.org").unwrap().link.is_some());
    }

    #[test]
    fn password_sign_in_for_members_comes_back_on() {
        let mut core = fresh();
        with_provider(&mut core);
        let ada = member(&core, "Ada", true);
        core.db().execute("UPDATE workspace_settings SET member_password_sign_in = 0", []).unwrap();
        assert_eq!(allow_password_sign_in(&core).unwrap().what, "turned password sign-in for Members on");
        assert!(get_sign_in_settings(&core, &ada, Nothing {}).unwrap().output.member_password_sign_in);
        assert_eq!(allow_password_sign_in(&core).unwrap().what, "password sign-in for Members was on already");
    }

    #[test]
    fn password_sign_in_turned_off_is_turned_on_also_without_an_identity_provider() {
        let core = fresh();
        core.db().execute("UPDATE workspace_settings SET member_password_sign_in = 0", []).unwrap();
        assert_eq!(allow_password_sign_in(&core).unwrap().what, "turned password sign-in for Members on");
        assert_eq!(crate::ops::identity_provider::password_sign_in_notice(&core).unwrap(), None);
    }

    #[test]
    fn a_member_is_made_workspace_admin() {
        let core = fresh();
        member(&core, "Grace", false);
        assert_eq!(make_admin(&core, "member-grace@example.org").unwrap().what, "made member-grace@example.org Workspace Admin");
        assert!(entry(&core, "member-grace@example.org").workspace_admin);
        assert_eq!(make_admin(&core, "member-grace@example.org").unwrap().what, "member-grace@example.org was Workspace Admin already");
    }

    #[test]
    fn a_guest_a_deactivated_member_and_an_unknown_address_are_not_made_workspace_admin() {
        let core = fresh();
        let admin = member(&core, "Ada", true);
        guest(&core, "Gus");
        let linus = member(&core, "Linus", false);
        deactivate_member(&core, &admin, MemberId { id: id_of(&linus) }).unwrap();
        let guest = make_admin(&core, "guest-gus@example.org").unwrap_err();
        assert_eq!(guest.message(), "A Guest cannot be made Workspace Admin. Make them a Member first.");
        let deactivated = make_admin(&core, "member-linus@example.org").unwrap_err();
        assert_eq!(deactivated.message(), "A deactivated Member cannot be made Workspace Admin.");
        assert_eq!(make_admin(&core, "eve@example.org").unwrap_err().kind(), "not_found");
        assert!(!entry(&core, "guest-gus@example.org").workspace_admin);
        assert!(!entry(&core, "member-linus@example.org").workspace_admin);
    }

    #[test]
    fn a_demo_refuses_every_command() {
        let mut core = fresh();
        core.core.set_demo(Some(demo()));
        member(&core, "Grace", false);
        core.db().execute("UPDATE workspace_settings SET member_password_sign_in = 0", []).unwrap();
        let refusals = [
            reset_password(&core, "member-grace@example.org").unwrap_err(),
            allow_password_sign_in(&core).unwrap_err(),
            make_admin(&core, "member-grace@example.org").unwrap_err(),
        ];
        for refused in refusals {
            assert_eq!(refused.kind(), "not_permitted");
            assert!(refused.message().starts_with("This Turtle is a Demo"), "{}", refused.message());
        }
        assert!(!entry(&core, "member-grace@example.org").workspace_admin);
    }

    #[test]
    fn whoever_runs_the_server_reaches_no_area() {
        let core = fresh();
        let refused = crate::ops::areas::list_areas(&core, &Principal::Operator, Nothing {}).unwrap_err();
        assert_eq!(refused.kind(), "not_permitted");
    }

    #[test]
    fn the_log_line_says_when_in_utc_which_command_and_what_it_did() {
        let done = Done { what: "made a password reset link for ada@example.org".into(), link: Some("/reset-password/secret".into()) };
        // 2026-12-08 10:00:00 UTC.
        assert_eq!(
            log_line(1_796_724_000, "reset-password", &done),
            "2026-12-08T10:00:00Z reset-password: made a password reset link for ada@example.org"
        );
    }
}
