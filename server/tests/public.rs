//! A Public Turtle (ADR-0015) as someone without an account, a search
//! engine and the operator see it, against one that is not public.

mod support;

use serde_json::{json, Value};
use support::{http, DemoEnv, Member, TestClient, TestServer};

/// An operation called by someone without an account: the status and the
/// body as JSON.
async fn anonymous(server: &TestServer, operation: &str, input: Value) -> (u16, Value) {
    let response = http::request(
        server.addr(),
        "POST",
        &format!("/api/{operation}"),
        &[("Content-Type", "application/json")],
        &input.to_string(),
    )
    .await;
    (response.status, serde_json::from_str(&response.body).unwrap_or(Value::Null))
}

async fn get(server: &TestServer, path: &str) -> http::Response {
    http::request(server.addr(), "GET", path, &[], "").await
}

/// What a Workspace Admin has written: a Handbook Area whose Page "Install"
/// links to a Page in the Personal Area and mentions Grace, carries a Tag
/// and an Attachment, and has the Page "Docker" beneath it.
struct Written {
    ada: Member,
    handbook: String,
    install: String,
    diary: String,
    attachment: String,
}

async fn write_handbook(server: &TestServer) -> Written {
    let ada = server.sign_up().await;
    let grace = server.invite(&ada, "Grace").await;
    let grace_id = grace.id().await;
    let areas = ada.call("list_areas", json!({})).await;
    let personal = areas["areas"][0]["id"].as_str().unwrap().to_string();
    let diary = ada.call("create_page", json!({"area_id": personal, "title": "Diary", "markdown": "Turtle salaries rise in May."})).await;
    let diary = diary["id"].as_str().unwrap().to_string();
    let handbook = ada.call("create_area", json!({"name": "Handbook"})).await["id"].as_str().unwrap().to_string();
    let markdown = format!(
        "Install Turtle in five minutes.\n\nSee [](turtle:{diary}) or ask [](turtle:member/{grace_id}).\n\n<script>alert(1)</script>\n"
    );
    let install = ada.call("create_page", json!({"area_id": handbook, "title": "Install & run", "markdown": markdown})).await;
    let install = install["id"].as_str().unwrap().to_string();
    ada.call("create_page", json!({"area_id": handbook, "parent_id": install, "title": "Docker", "markdown": "Use compose."})).await;
    ada.call("add_tag", json!({"page_id": install, "tag": "Runbook"})).await;
    ada.call("add_tag", json!({"page_id": diary, "tag": "Salaries"})).await;
    // "hello" in base64.
    let attached = ada.call("attach_file", json!({"page_id": install, "name": "notes.txt", "content": "aGVsbG8="})).await;
    let attachment = attached["id"].as_str().unwrap().to_string();
    Written { ada, handbook, install, diary, attachment }
}

#[tokio::test]
async fn a_turtle_that_is_not_public_answers_nobody_signed_in_as_before_and_refuses_crawlers() {
    let server = TestServer::start().await;
    let written = write_handbook(&server).await;

    let (status, refused) = anonymous(&server, "list_areas", json!({})).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["error"]["message"], "Sign in first.");
    let (_, session) = anonymous(&server, "get_session", json!({})).await;
    assert_eq!(session["public"], false);
    assert_eq!(get(&server, &format!("/api/attachments/{}", written.attachment)).await.status, 401);

    let robots = get(&server, "/robots.txt").await;
    assert_eq!(robots.body, "User-agent: *\nDisallow: /\n");
    assert_eq!(get(&server, "/sitemap.xml").await.status, 404);
    // The web app as it is, or a note that this build lacks it: nothing of the Page either way.
    let page = get(&server, &format!("/p/{}/install-run", written.install)).await;
    assert!(!page.body.contains("Install Turtle in five minutes"), "{}", page.body);
}

#[tokio::test]
async fn nobody_signed_in_reads_a_public_turtle_but_its_personal_areas() {
    let server = TestServer::start_public(None).await;
    let written = write_handbook(&server).await;

    let (_, session) = anonymous(&server, "get_session", json!({})).await;
    assert_eq!((session["public"].clone(), session["member"].clone()), (json!(true), Value::Null));
    let (status, areas) = anonymous(&server, "list_areas", json!({})).await;
    assert_eq!(status, 200, "{areas}");
    assert_eq!(areas["areas"], json!([{"id": written.handbook, "name": "Handbook", "role": "read", "personal": false, "partial": false, "default_template_id": null, "icon": null, "color": null}]));
    let (status, tree) = anonymous(&server, "get_tree", json!({"area_id": written.handbook})).await;
    assert_eq!((status, tree["entries"][0]["title"].clone()), (200, json!("Install & run")));

    let (status, page) = anonymous(&server, "get_page", json!({"id": written.install})).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(page["role"], "read");
    assert_eq!(page["tags"], json!(["runbook"]));
    assert_eq!(page["last_edited"]["by"], json!([]), "nobody signed in is not told who wrote it");

    let attachment = get(&server, &format!("/api/attachments/{}", written.attachment)).await;
    assert_eq!((attachment.status, attachment.body.as_str()), (200, "hello"));
    let (status, tags) = anonymous(&server, "list_tags", json!({})).await;
    assert_eq!((status, tags), (200, json!({"tags": ["runbook"]})));

    // The search index takes in changes within a second or two.
    let mut found = Value::Null;
    for _ in 0..50 {
        let (status, results) = anonymous(&server, "search", json!({"query": "Turtle"})).await;
        assert_eq!(status, 200, "{results}");
        if !results["results"].as_array().unwrap().is_empty() {
            found = results;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let titles: Vec<&str> = found["results"].as_array().unwrap().iter().map(|result| result["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Install & run"], "the Personal Area's Diary stays out");

    let (status, hidden) = anonymous(&server, "get_page", json!({"id": written.diary})).await;
    assert_eq!((status, hidden["error"]["message"].clone()), (404, json!("There is no such Page.")));
    let (_, people) = anonymous(&server, "get_mentioned_people", json!({"page_id": written.install, "person_ids": ["made-up"]})).await;
    assert_eq!(people, json!({"people": []}));
}

#[tokio::test]
async fn nobody_signed_in_is_refused_what_is_not_reading_in_a_public_turtle() {
    let server = TestServer::start_public(None).await;
    let written = write_handbook(&server).await;
    let grace_id = {
        let profiles = written.ada.call("list_profiles", json!({})).await;
        profiles["profiles"].as_array().unwrap().iter().find(|p| p["name"] == "Grace").unwrap()["id"].as_str().unwrap().to_string()
    };

    // A Mention in a Page read without an account names the person, and no more.
    let (_, people) = anonymous(&server, "get_mentioned_people", json!({"page_id": written.install, "person_ids": [grace_id]})).await;
    assert_eq!(people, json!({"people": [{"id": grace_id, "name": "Grace", "profile": null}]}));

    for (operation, input) in [
        ("list_versions", json!({"page_id": written.install})),
        ("get_version", json!({"page_id": written.install, "number": 1})),
        ("get_profile", json!({"id": grace_id})),
        ("list_profiles", json!({})),
        ("get_trash", json!({"area_id": written.handbook})),
        ("list_deleted_areas", json!({})),
        ("export", json!({"area_id": written.handbook})),
        ("get_page_markdown", json!({"page_id": written.install})),
        ("create_page", json!({"area_id": written.handbook, "title": "Spam"})),
        ("replace_page", json!({"page_id": written.install, "markdown": "Defaced."})),
        ("add_tag", json!({"page_id": written.install, "tag": "Spam"})),
    ] {
        let (status, refused) = anonymous(&server, operation, input).await;
        assert_eq!(status, 403, "{operation}: {refused}");
    }
    let (_, refused) = anonymous(&server, "create_page", json!({"area_id": written.handbook, "title": "Spam"})).await;
    assert_eq!(refused["error"]["message"], "Sign in first.");
    assert_eq!(get(&server, &format!("/api/profile_pictures/{grace_id}")).await.status, 401);
    let markdown = http::request(server.addr(), "PUT", &format!("/api/pages/{}/markdown", written.install), &[], "Defaced.").await;
    assert_eq!(markdown.status, 401);
    let mcp = http::request(server.addr(), "POST", "/mcp", &[("Content-Type", "application/json")], "{}").await;
    assert_eq!(mcp.status, 401);
}

#[tokio::test]
async fn nobody_signed_in_reads_a_page_live_but_changes_nothing_and_sees_nobody() {
    let server = TestServer::start_public(None).await;
    let written = write_handbook(&server).await;
    let writer = server.connect(&written.ada, &written.install).await;
    writer.set_presence(r#"{"user":{"name":"Ada"}}"#);

    let reader = TestClient::connect(server.addr(), &written.install, None).await;
    reader.wait_until("the content arrives", |content| content.paragraphs.first().is_some_and(|text| text.starts_with("Install Turtle"))).await;
    writer.append_paragraph("Added while someone reads.");
    reader.wait_until("the change arrives", |content| content.paragraphs.iter().any(|text| text == "Added while someone reads.")).await;

    reader.append_paragraph("Defaced by a reader.");
    reader.set_presence(r#"{"user":{"name":"Mallory"}}"#);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let seen = writer.content();
    assert!(!seen.paragraphs.iter().any(|text| text == "Defaced by a reader."), "{seen:#?}");
    assert!(seen.others.is_empty(), "the reader shows no presence: {seen:#?}");
    assert!(reader.content().others.is_empty(), "the reader sees nobody's presence");
}

#[tokio::test]
async fn a_search_engine_gets_a_pages_content_a_sitemap_and_robots_rules() {
    let server = TestServer::start_public(Some("https://docs.example.org")).await;
    let written = write_handbook(&server).await;

    let page = get(&server, &format!("/p/{}", written.install)).await;
    assert_eq!(page.status, 200);
    assert_eq!(page.header("content-type"), Some("text/html; charset=utf-8"));
    let html = page.body;
    assert!(html.contains("<title>Install &amp; run · Turtle</title>"), "{html}");
    assert!(html.contains(r#"<meta name="description" content="Install Turtle in five minutes." />"#), "{html}");
    let canonical = format!(r#"<link rel="canonical" href="https://docs.example.org/p/{}/install-run" />"#, written.install);
    assert!(html.contains(&canonical), "{html}");
    assert!(html.contains("<h1>Install &amp; run</h1>"), "{html}");
    assert!(html.contains("<p>Install Turtle in five minutes.</p>"), "{html}");
    assert!(html.contains("@Grace"), "a Mention shows the name: {html}");
    assert!(!html.contains("/u/") && !html.contains("example.org\"") && !html.contains("grace@"), "no Profile or email: {html}");
    assert!(!html.contains(&written.diary) && !html.contains("Diary"), "a Page in a Personal Area stays out: {html}");
    assert!(!html.contains("<script>alert(1)"), "HTML in a Page is text: {html}");
    assert!(html.contains(">Docker</a>"), "the Pages beneath are linked: {html}");

    let area = get(&server, &format!("/a/{}/handbook", written.handbook)).await.body;
    assert!(area.contains("<title>Handbook · Turtle</title>") && area.contains(">Install &amp; run</a>"), "{area}");

    let sitemap = get(&server, "/sitemap.xml").await;
    assert_eq!(sitemap.status, 200);
    let locations: Vec<&str> = sitemap.body.split("<loc>").skip(1).map(|rest| rest.split("</loc>").next().unwrap()).collect();
    assert_eq!(locations.len(), 3, "{}", sitemap.body);
    assert_eq!(locations[0], format!("https://docs.example.org/a/{}/handbook", written.handbook));
    assert!(locations.iter().any(|loc| loc.ends_with("/docker")), "{}", sitemap.body);
    assert!(!sitemap.body.contains(&written.diary), "{}", sitemap.body);

    let robots = get(&server, "/robots.txt").await.body;
    for rule in ["Allow: /p/", "Allow: /a/", "Disallow: /api/", "Disallow: /search", "Disallow: /settings/", "Disallow: /sign-in", "Disallow: /setup", "Disallow: /join/", "Disallow: /reset-password/", "Sitemap: https://docs.example.org/sitemap.xml"] {
        assert!(robots.lines().any(|line| line == rule), "{rule}: {robots}");
    }
}

#[tokio::test]
async fn a_public_demo_is_read_without_an_account_but_refuses_crawlers() {
    let demo = DemoEnv { email: Some("grace@example.org".into()), password: Some("try turtle now".into()), reset_hours: None };
    let server = TestServer::start_public_demo(demo).await;
    let written = write_handbook(&server).await;

    assert_eq!(anonymous(&server, "list_areas", json!({})).await.0, 200);
    assert_eq!(get(&server, "/robots.txt").await.body, "User-agent: *\nDisallow: /\n");
    assert_eq!(get(&server, "/sitemap.xml").await.status, 404);
    let page = get(&server, &format!("/p/{}", written.install)).await.body;
    assert!(!page.contains("Install Turtle in five minutes"), "{page}");
}

#[tokio::test]
async fn turtle_refuses_to_start_with_a_public_setting_it_does_not_know() {
    let said = TestServer::refuses_to_start_public("yes").await;
    assert!(said.contains("TURTLE_PUBLIC must be true or false"), "{said}");
}

#[tokio::test]
async fn nobody_signed_in_gets_a_pages_markdown_file_from_its_md_address() {
    let server = TestServer::start_public(Some("https://docs.example.org")).await;
    let written = write_handbook(&server).await;

    for path in [format!("/p/{}.md", written.install), format!("/p/{}/install-run.md", written.install)] {
        let file = get(&server, &path).await;
        assert_eq!(file.status, 200, "{path}: {}", file.body);
        assert_eq!(file.header("content-type"), Some("text/markdown; charset=utf-8"));
        let source = format!("https://docs.example.org/p/{}/install-run", written.install);
        assert!(
            file.body.starts_with(&format!("# Install & run\n\n> Install Turtle in five minutes.\n\nSource: {source}\n\nInstall Turtle in five minutes.\n\nSee  or ask Grace.\n")),
            "{}",
            file.body
        );
        assert!(!file.body.contains("turtle:"), "{}", file.body);
    }

    assert_eq!(get(&server, &format!("/p/{}.md", written.diary)).await.status, 404);
    assert_eq!(get(&server, "/p/no-such-page.md").await.status, 404);
}

#[tokio::test]
async fn a_turtle_that_is_not_public_gives_a_pages_markdown_file_to_those_signed_in_who_may_read_it() {
    let server = TestServer::start_with_public_url("https://wiki.example.org").await;
    let written = write_handbook(&server).await;
    let path = format!("/p/{}/install-run.md", written.install);

    let file = http::request(server.addr(), "GET", &path, &[("Cookie", &written.ada.cookie)], "").await;
    assert_eq!(file.status, 200, "{}", file.body);
    assert!(file.body.starts_with("# Install & run\n"), "{}", file.body);
    let created = written.ada.call("create_token", json!({"name": "Reader", "read_only": true})).await;
    let bearer = format!("Bearer {}", created["value"].as_str().unwrap());
    let by_token = http::request(server.addr(), "GET", &path, &[("Authorization", &bearer)], "").await;
    assert_eq!((by_token.status, by_token.body), (200, file.body));

    assert_eq!(get(&server, &path).await.status, 401);
    let gus = server.invite(&written.ada, "Gus").await;
    let hidden = http::request(server.addr(), "GET", &format!("/p/{}.md", written.diary), &[("Cookie", &gus.cookie)], "").await;
    assert_eq!(hidden.status, 404);

    // An Agent still gets turtle: addresses to write back.
    let markdown = http::request(server.addr(), "GET", &format!("/api/pages/{}/markdown", written.install), &[("Cookie", &written.ada.cookie)], "").await;
    assert!(markdown.body.contains("turtle:member/"), "{}", markdown.body);
}

#[tokio::test]
async fn a_public_turtle_lists_every_page_anyone_reads_in_llms_txt_and_holds_them_in_llms_full_txt() {
    let server = TestServer::start_public(Some("https://docs.example.org")).await;
    let written = write_handbook(&server).await;
    let ada = &written.ada;
    let guides = ada.call("create_folder", json!({"area_id": written.handbook, "title": "Guides"})).await["id"].as_str().unwrap().to_string();
    let upgrade = ada.call("create_page", json!({"area_id": written.handbook, "parent_id": guides, "title": "Upgrade", "markdown": "## Steps"})).await;
    let upgrade = upgrade["id"].as_str().unwrap().to_string();
    let docker = ada.call("get_tree", json!({"area_id": written.handbook})).await["entries"][0]["children"][0]["id"].as_str().unwrap().to_string();
    ada.call("create_area", json!({"name": "Archive"})).await;
    let base = "https://docs.example.org";

    let index = get(&server, "/llms.txt").await;
    assert_eq!(index.status, 200);
    assert_eq!(index.header("content-type"), Some("text/plain; charset=utf-8"));
    assert_eq!(
        index.body,
        format!(
            "# docs.example.org\n\n## Archive\n\n## Handbook\n\n- [Install & run]({base}/p/{install}/install-run.md): Install Turtle in five minutes.\n  - [Docker]({base}/p/{docker}/docker.md): Use compose.\n- Guides\n  - [Upgrade]({base}/p/{upgrade}/upgrade.md)\n",
            install = written.install
        )
    );

    let full = get(&server, "/llms-full.txt").await;
    assert_eq!(full.status, 200);
    let mut files = Vec::new();
    for page in [&written.install, &docker, &upgrade] {
        files.push(get(&server, &format!("/p/{page}.md")).await.body);
    }
    assert_eq!(full.body, files.join("\n---\n\n"));
    assert!(!full.body.contains("salaries"), "a Personal Area stays out");

    let robots = get(&server, "/robots.txt").await.body;
    for rule in ["Allow: /llms.txt", "Allow: /llms-full.txt"] {
        assert!(robots.lines().any(|line| line == rule), "{rule}: {robots}");
    }
    let sitemap = get(&server, "/sitemap.xml").await.body;
    assert!(!sitemap.contains(".md<"), "{sitemap}");
    let page = get(&server, &format!("/p/{}", written.install)).await.body;
    let alternate = format!(r#"<link rel="alternate" type="text/markdown" href="{base}/p/{}/install-run.md" />"#, written.install);
    assert!(page.contains(&alternate), "{page}");
}

#[tokio::test]
async fn there_is_no_llms_txt_in_a_turtle_that_is_not_public_or_is_a_demo() {
    let server = TestServer::start().await;
    assert_eq!(get(&server, "/llms.txt").await.status, 404);
    assert_eq!(get(&server, "/llms-full.txt").await.status, 404);
    let demo = DemoEnv { email: Some("grace@example.org".into()), password: Some("try turtle now".into()), reset_hours: None };
    let demo = TestServer::start_public_demo(demo).await;
    assert_eq!(get(&demo, "/llms.txt").await.status, 404);
    assert_eq!(get(&demo, "/llms-full.txt").await.status, 404);
}
