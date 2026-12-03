use super::fake::{decode, FakeProvider, Flaw, Person, CLIENT_ID, CLIENT_SECRET};
use super::*;
use serde_json::{json, Value};

const PUBLIC_URL: &str = "https://turtle.example.org";

fn env_for(issuer: &str) -> OidcEnv {
    OidcEnv {
        issuer: Some(issuer.into()),
        client_id: Some(CLIENT_ID.into()),
        client_secret: Some(CLIENT_SECRET.into()),
        name: Some("Example ID".into()),
        trust_email_without_verified: None,
        groups_claim: None,
        extra_scopes: None,
    }
}

fn public_url() -> PublicUrl {
    PublicUrl::parse(PUBLIC_URL).unwrap()
}

fn provider_for(fake: &FakeProvider) -> Arc<Provider> {
    provider_with(&env_for(&fake.issuer))
}

fn provider_with(env: &OidcEnv) -> Arc<Provider> {
    let settings = from_settings(env, Some(&public_url())).unwrap().expect("a provider is set up");
    Arc::new(Provider::new(settings, &public_url()))
}

/// A provider whose ID tokens list people's groups in `groups`.
fn provider_with_groups(fake: &FakeProvider) -> Arc<Provider> {
    provider_with(&OidcEnv { groups_claim: Some("groups".into()), ..env_for(&fake.issuer) })
}

fn ada() -> Person {
    Person::verified("subject-ada", "ada@example.org", "Ada Lovelace")
}

/// The value of a query parameter of an address.
fn parameter(address: &str, name: &str) -> Option<String> {
    let query = address.split_once('?')?.1;
    query.split('&').filter_map(|pair| pair.split_once('=')).find(|(found, _)| *found == name).map(|(_, value)| decode(value))
}

/// Signs `person` in through the fake provider, as a browser would, and
/// returns Turtle's verdict on the answer.
async fn sign_in(provider: &Arc<Provider>, fake: &FakeProvider, person: Person, flaw: Flaw) -> Result<(ProviderIdentity, String), Failure> {
    fake.signs_in_with(person, flaw);
    let begun = provider.clone();
    let (secret, address) = tokio::task::spawn_blocking(move || begun.begin("/p/roadmap")).await.unwrap().unwrap();
    let back = fake.authorize(&address);
    let answer = Answer { code: parameter(&back, "code"), state: parameter(&back, "state"), error: None };
    let finishing = provider.clone();
    tokio::task::spawn_blocking(move || finishing.finish(Some(&secret), &answer)).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn someone_the_provider_signs_in_is_named_with_their_claims_and_where_they_were_going() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);

    let (identity, return_to) = sign_in(&provider, &fake, ada(), Flaw::None).await.unwrap();

    assert_eq!(
        identity,
        ProviderIdentity {
            issuer: fake.issuer.clone(),
            subject: "subject-ada".into(),
            email: Some("ada@example.org".into()),
            email_verified: Some(true),
            name: Some("Ada Lovelace".into()),
            groups: None,
        }
    );
    assert_eq!(return_to, "/p/roadmap");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_authorization_request_uses_pkce_a_state_a_nonce_and_the_registered_redirect_address() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    let begun = provider.clone();
    let (_, address) = tokio::task::spawn_blocking(move || begun.begin("/")).await.unwrap().unwrap();

    assert!(address.starts_with(&format!("{}/authorize?", fake.issuer)), "{address}");
    assert_eq!(parameter(&address, "response_type").as_deref(), Some("code"));
    assert_eq!(parameter(&address, "client_id").as_deref(), Some(CLIENT_ID));
    assert_eq!(parameter(&address, "redirect_uri").as_deref(), Some("https://turtle.example.org/oidc/callback"));
    assert_eq!(parameter(&address, "scope").as_deref(), Some("openid email profile"));
    assert_eq!(parameter(&address, "code_challenge_method").as_deref(), Some("S256"));
    for name in ["state", "nonce", "code_challenge"] {
        assert!(parameter(&address, name).is_some_and(|value| value.len() >= 43), "{name} in {address}");
    }
    assert!(!address.contains(CLIENT_SECRET));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_id_token_signed_with_es256_is_accepted_as_well() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    assert!(sign_in(&provider, &fake, ada(), Flaw::Es256).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_flawed_id_token_is_refused() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    for flaw in [
        Flaw::ForeignKey,
        Flaw::BrokenSignature,
        Flaw::WrongIssuer,
        Flaw::WrongAudience,
        Flaw::WrongNonce,
        Flaw::Expired,
        Flaw::Unsigned,
        Flaw::Hs256,
    ] {
        let refused = sign_in(&provider, &fake, ada(), flaw).await.unwrap_err();
        assert_eq!(refused.problem, Problem::Failed, "{flaw:?}: {}", refused.logged);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_algorithm_the_provider_does_not_announce_is_refused() {
    let fake = FakeProvider::start().await;
    fake.announces(&["RS256"]);
    let provider = provider_for(&fake);
    let refused = sign_in(&provider, &fake, ada(), Flaw::Es256).await.unwrap_err();
    assert!(refused.logged.contains("does not announce"), "{}", refused.logged);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_without_a_key_id_may_use_the_only_key_of_its_kind() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    assert!(sign_in(&provider, &fake, ada(), Flaw::NoKeyId).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_answer_is_refused_with_a_wrong_or_reused_state_and_in_another_browser() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    fake.signs_in(ada());
    let begin = |provider: Arc<Provider>| async move { tokio::task::spawn_blocking(move || provider.begin("/")).await.unwrap().unwrap() };
    let finish = |provider: Arc<Provider>, secret: Option<String>, answer: Answer| async move {
        tokio::task::spawn_blocking(move || provider.finish(secret.as_deref(), &answer)).await.unwrap()
    };

    // A state other than the one sent.
    let (secret, address) = begin(provider.clone()).await;
    let back = fake.authorize(&address);
    let forged = Answer { code: parameter(&back, "code"), state: Some("forged".into()), error: None };
    assert_eq!(finish(provider.clone(), Some(secret.clone()), forged).await.unwrap_err().problem, Problem::Again);
    // The sign-in is used up by the refusal.
    let genuine = Answer { code: parameter(&back, "code"), state: parameter(&back, "state"), error: None };
    assert_eq!(finish(provider.clone(), Some(secret), genuine).await.unwrap_err().problem, Problem::Again);

    // The right answer, but in a browser without the cookie.
    let (_, address) = begin(provider.clone()).await;
    let back = fake.authorize(&address);
    let answer = Answer { code: parameter(&back, "code"), state: parameter(&back, "state"), error: None };
    assert_eq!(finish(provider.clone(), None, answer).await.unwrap_err().problem, Problem::Again);

    // A state used once already.
    let (secret, address) = begin(provider.clone()).await;
    let back = fake.authorize(&address);
    let answer = || Answer { code: parameter(&back, "code"), state: parameter(&back, "state"), error: None };
    assert!(finish(provider.clone(), Some(secret.clone()), answer()).await.is_ok());
    assert_eq!(finish(provider.clone(), Some(secret), answer()).await.unwrap_err().problem, Problem::Again);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_used_twice_is_refused_by_the_provider_and_so_by_turtle() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    fake.signs_in(ada());
    let begun = provider.clone();
    let (secret, address) = tokio::task::spawn_blocking(move || begun.begin("/")).await.unwrap().unwrap();
    let back = fake.authorize(&address);
    let code = parameter(&back, "code");
    let first = Answer { code: code.clone(), state: parameter(&back, "state"), error: None };
    let finishing = provider.clone();
    assert!(tokio::task::spawn_blocking(move || finishing.finish(Some(&secret), &first)).await.unwrap().is_ok());

    // A second sign-in in the same browser presents the old code.
    let begun = provider.clone();
    let (secret, address) = tokio::task::spawn_blocking(move || begun.begin("/")).await.unwrap().unwrap();
    let state = parameter(&address, "state");
    let replayed = Answer { code, state, error: None };
    let finishing = provider.clone();
    let refused = tokio::task::spawn_blocking(move || finishing.finish(Some(&secret), &replayed)).await.unwrap().unwrap_err();
    assert_eq!(refused.problem, Problem::Failed);
    assert!(refused.logged.contains("invalid_grant"), "{}", refused.logged);
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_the_provider_down_is_told_apart_from_a_failure() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    let begun = provider.clone();
    let (secret, address) = tokio::task::spawn_blocking(move || begun.begin("/")).await.unwrap().unwrap();
    let answer = Answer { code: None, state: parameter(&address, "state"), error: Some("access_denied".into()) };
    let finishing = provider.clone();
    let refused = tokio::task::spawn_blocking(move || finishing.finish(Some(&secret), &answer)).await.unwrap().unwrap_err();
    assert_eq!(refused.problem, Problem::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn keys_are_fetched_when_first_needed_and_again_for_an_unknown_key_but_not_more_than_once_a_minute() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    assert_eq!(fake.key_fetches(), 0, "nothing is fetched before someone signs in");

    sign_in(&provider, &fake, ada(), Flaw::None).await.unwrap();
    sign_in(&provider, &fake, ada(), Flaw::None).await.unwrap();
    assert_eq!(fake.key_fetches(), 1, "known keys are kept");

    // A key the provider does not publish: fetched again once, then not.
    sign_in(&provider, &fake, ada(), Flaw::ForeignKey).await.unwrap_err();
    fake.rotate_keys();
    let refused = sign_in(&provider, &fake, ada(), Flaw::None).await.unwrap_err();
    assert!(refused.logged.contains("does not publish"), "{}", refused.logged);
    assert_eq!(fake.key_fetches(), 1, "the keys were fetched less than a minute ago");

    provider.keys.lock().unwrap().fetched = Some(Instant::now() - KEYS_REFETCH_INTERVAL);
    assert!(sign_in(&provider, &fake, ada(), Flaw::None).await.is_ok(), "the rotated key is fetched");
    assert_eq!(fake.key_fetches(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_client_secret_goes_only_to_the_token_endpoint_and_into_no_failure() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    sign_in(&provider, &fake, ada(), Flaw::None).await.unwrap();
    let mut logged = Vec::new();
    for flaw in [Flaw::Hs256, Flaw::WrongAudience, Flaw::ForeignKey] {
        logged.push(sign_in(&provider, &fake, ada(), flaw).await.unwrap_err().logged);
    }
    assert!(fake.token_requests().iter().all(|request| request.starts_with("Basic ")));
    for line in logged {
        assert!(!line.contains(CLIENT_SECRET) && !line.contains("code-"), "{line}");
    }
    assert!(!format!("{:?}", provider.settings).contains(CLIENT_SECRET));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_provider_is_said_to_be_so() {
    // Nothing listens on this port once the listener is dropped.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let issuer = format!("http://{}/realm", listener.local_addr().unwrap());
    drop(listener);
    let settings = from_settings(&env_for(&issuer), Some(&public_url())).unwrap().unwrap();
    let provider = Arc::new(Provider::new(settings, &public_url()));
    let refused = tokio::task::spawn_blocking(move || provider.begin("/")).await.unwrap().unwrap_err();
    assert_eq!(refused.problem, Problem::Unreachable);
}

#[test]
fn signing_in_through_a_provider_needs_all_of_its_settings_and_a_public_url() {
    assert!(from_settings(&OidcEnv::default(), None).unwrap().is_none());
    let blank = OidcEnv { issuer: Some("  ".into()), ..OidcEnv::default() };
    assert!(from_settings(&blank, None).unwrap().is_none());

    let without_secret = OidcEnv { client_secret: None, ..env_for("https://id.example.org") };
    let refused = from_settings(&without_secret, Some(&public_url())).unwrap_err().to_string();
    assert!(refused.contains("TURTLE_OIDC_CLIENT_SECRET"), "{refused}");

    let refused = from_settings(&env_for("https://id.example.org"), None).unwrap_err().to_string();
    assert!(refused.contains("TURTLE_PUBLIC_URL"), "{refused}");

    let name_only = OidcEnv { name: Some("Example ID".into()), ..OidcEnv::default() };
    assert!(from_settings(&name_only, None).is_err());

    let unnamed = OidcEnv { name: None, ..env_for("https://id.example.org") };
    assert_eq!(from_settings(&unnamed, Some(&public_url())).unwrap().unwrap().name, "single sign-on");
}

#[test]
fn the_issuer_is_https_or_http_on_a_loopback_address() {
    for issuer in [
        "https://login.microsoftonline.com/tenant/v2.0",
        "https://accounts.google.com",
        "https://id.example.org/realms/staff/",
        "http://127.0.0.1:8080/realms/staff",
        "http://localhost:9000",
        "http://[::1]:9000",
    ] {
        assert!(from_settings(&env_for(issuer), Some(&public_url())).is_ok(), "{issuer}");
    }
    for issuer in ["http://id.example.org", "id.example.org", "https://", "https://id.example.org/?a=1", "ftp://id.example.org"] {
        let refused = from_settings(&env_for(issuer), Some(&public_url())).unwrap_err().to_string();
        assert!(refused.contains("TURTLE_OIDC_ISSUER"), "{issuer}: {refused}");
    }
}

#[test]
fn trusting_an_address_without_email_verified_is_a_setting_that_is_off_by_default() {
    let parsed = |value: Option<&str>| {
        let env = OidcEnv { trust_email_without_verified: value.map(String::from), ..env_for("https://id.example.org") };
        from_settings(&env, Some(&public_url())).map(|settings| settings.unwrap().trust_email_without_verified)
    };
    assert!(!parsed(None).unwrap());
    assert!(!parsed(Some("false")).unwrap());
    assert!(parsed(Some("true")).unwrap());
    assert!(parsed(Some("yes")).is_err());
}

#[test]
fn only_a_path_inside_this_turtle_is_returned_to() {
    for (asked, landing) in [
        (Some("/p/roadmap?x=1"), "/p/roadmap?x=1"),
        (Some("/authorize?client_id=a&state=b"), "/authorize?client_id=a&state=b"),
        (None, "/"),
        (Some("https://evil.example.org/"), "/"),
        (Some("//evil.example.org/"), "/"),
        (Some("/\\evil.example.org"), "/"),
        (Some("/ok\r\nSet-Cookie: x=1"), "/"),
        (Some("relative"), "/"),
        (Some("/p/b\u{fc}cher"), "/"),
        (Some("/p/b%C3%BCcher"), "/p/b%C3%BCcher"),
    ] {
        assert_eq!(return_path(asked), landing, "{asked:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn starting_endless_sign_ins_keeps_nobody_else_from_signing_in() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    let flooding = provider.clone();
    tokio::task::spawn_blocking(move || {
        for _ in 0..MOST_PENDING {
            flooding.begin("/").unwrap();
        }
    })
    .await
    .unwrap();

    let (identity, _) = sign_in(&provider, &fake, ada(), Flaw::None).await.unwrap();

    assert_eq!(identity.subject, "subject-ada");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_endpoint_that_is_down_is_said_to_be_unreachable() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);

    let refused = sign_in(&provider, &fake, ada(), Flaw::TokenEndpointDown).await.unwrap_err();

    assert_eq!(refused.problem, Problem::Unreachable);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_groups_claim_is_read_as_a_list_or_as_a_single_string() {
    let fake = FakeProvider::start().await;
    let provider = provider_with_groups(&fake);
    let cases = [
        (json!(["staff", "platform-team"]), vec!["staff", "platform-team"]),
        (json!("staff"), vec!["staff"]),
        (json!([]), vec![]),
        // Anything but a string in the list is skipped.
        (json!(["staff", 7, null]), vec!["staff"]),
    ];
    for (claim, expected) in cases {
        let person = ada().with_claim("groups", claim.clone());
        let (identity, _) = sign_in(&provider, &fake, person, Flaw::None).await.unwrap();
        let expected: Vec<String> = expected.into_iter().map(String::from).collect();
        assert_eq!(identity.groups, Some(expected), "{claim}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_without_the_groups_claim_lists_no_groups_rather_than_an_empty_list() {
    let fake = FakeProvider::start().await;
    let provider = provider_with_groups(&fake);
    for person in [ada(), ada().with_claim("groups", Value::Null), ada().with_claim("groups", json!({ "src1": "endpoint" }))] {
        let (identity, _) = sign_in(&provider, &fake, person, Flaw::None).await.unwrap();
        assert_eq!(identity.groups, None);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_groups_claim_setting_no_groups_are_read() {
    let fake = FakeProvider::start().await;
    let provider = provider_for(&fake);
    let (identity, _) = sign_in(&provider, &fake, ada().with_claim("groups", json!(["staff"])), Flaw::None).await.unwrap();
    assert_eq!(identity.groups, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn extra_scopes_are_asked_for_besides_openid_email_and_profile() {
    let fake = FakeProvider::start().await;
    let provider = provider_with(&OidcEnv { extra_scopes: Some(" groups  email offline_access groups ".into()), ..env_for(&fake.issuer) });
    let begun = provider.clone();
    let (_, address) = tokio::task::spawn_blocking(move || begun.begin("/")).await.unwrap().unwrap();
    assert_eq!(parameter(&address, "scope").as_deref(), Some("openid email profile groups offline_access"));
}

#[test]
fn the_groups_claim_and_extra_scopes_must_be_well_formed_and_need_a_provider() {
    let env = |groups_claim: Option<&str>, extra_scopes: Option<&str>| OidcEnv {
        groups_claim: groups_claim.map(String::from),
        extra_scopes: extra_scopes.map(String::from),
        ..env_for("https://id.example.org")
    };
    let settings = from_settings(&env(Some(" groups "), Some("groups")), Some(&public_url())).unwrap().unwrap();
    assert_eq!((settings.groups_claim.as_deref(), settings.extra_scopes.as_slice()), (Some("groups"), &["groups".to_string()][..]));
    assert_eq!(settings.for_ops().groups_claim.as_deref(), Some("groups"));
    let unset = from_settings(&env(Some("  "), None), Some(&public_url())).unwrap().unwrap();
    assert_eq!(unset.groups_claim, None);

    for (claim, scopes) in [(Some("my groups"), None), (Some("email"), None), (None, Some("groups \"all\""))] {
        let refused = from_settings(&env(claim, scopes), Some(&public_url())).unwrap_err().to_string();
        assert!(refused.contains("TURTLE_OIDC_GROUPS_CLAIM") || refused.contains("TURTLE_OIDC_EXTRA_SCOPES"), "{refused}");
    }
    for alone in [
        OidcEnv { groups_claim: Some("groups".into()), ..OidcEnv::default() },
        OidcEnv { extra_scopes: Some("groups".into()), ..OidcEnv::default() },
    ] {
        let refused = from_settings(&alone, Some(&public_url())).unwrap_err().to_string();
        assert!(refused.contains("need TURTLE_OIDC_ISSUER"), "{refused}");
    }
}
