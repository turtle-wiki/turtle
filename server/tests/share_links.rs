//! Share Links as someone given one sees them: the address read without an
//! account, its password, and what it leaves out.

mod support;

use serde_json::{json, Value};
use support::{http, Member, TestServer};

async fn get(server: &TestServer, path: &str, cookie: Option<&str>) -> http::Response {
    let headers: Vec<(&str, &str)> = cookie.map(|cookie| ("Cookie", cookie)).into_iter().collect();
    http::request(server.addr(), "GET", path, &headers, "").await
}

/// A Handbook Area of Ada's: the Page "Install" beneath the Folder
/// "Guides", which also holds the Folder "HR" with Grants of its own and
/// the Page "Salaries" in it, beside the Page "Welcome" at the top.
struct Handbook {
    ada: Member,
    area: String,
    guides: String,
    install: String,
    salaries: String,
    inside: String,
    outside: String,
}

async fn handbook(server: &TestServer) -> Handbook {
    let ada = server.sign_up().await;
    let area = ada.call("create_area", json!({"name": "Handbook"})).await["id"].as_str().unwrap().to_string();
    let create = |kind: &'static str, parent: Option<String>, title: &'static str, markdown: &'static str| {
        let ada = &ada;
        let area = area.clone();
        async move {
            let input = json!({"area_id": area, "parent_id": parent, "title": title, "markdown": markdown});
            ada.call(kind, input).await["id"].as_str().unwrap().to_string()
        }
    };
    create("create_page", None, "Welcome", "Hello, visitors.").await;
    let guides = create("create_folder", None, "Guides", "").await;
    let install = create("create_page", Some(guides.clone()), "Install", "").await;
    let hr = create("create_folder", Some(guides.clone()), "HR", "").await;
    let salaries = create("create_page", Some(hr.clone()), "Salaries", "Pay rises in May.").await;
    ada.call("break_inheritance", json!({"entry_id": hr})).await;
    // "hello" and "secret" in base64.
    let attach = |page: String, content: &'static str| {
        let ada = &ada;
        async move { ada.call("attach_file", json!({"page_id": page, "name": "notes.txt", "content": content})).await["id"].as_str().unwrap().to_string() }
    };
    let inside = attach(install.clone(), "aGVsbG8=").await;
    let outside = attach(salaries.clone(), "c2VjcmV0").await;
    let markdown = format!("Run the binary.\n\n![Diagram](/api/attachments/{inside})\n\nSee [](turtle:{salaries}).\n");
    ada.call("replace_page", json!({"page_id": install, "markdown": markdown})).await;
    Handbook { ada, area, guides, install, salaries, inside, outside }
}

async fn share(member: &Member, input: Value) -> String {
    let link = member.call("create_share_link", input).await;
    let address = link["address"].as_str().unwrap();
    address.strip_prefix(address.split("/s/").next().unwrap()).unwrap().to_string()
}

fn assert_not_indexed(response: &http::Response) {
    assert_eq!(response.header("X-Robots-Tag"), Some("noindex, nofollow"), "{response:?}");
    assert_eq!(response.header("Referrer-Policy"), Some("no-referrer"));
    assert!(response.body.contains("<meta name=\"robots\" content=\"noindex, nofollow\""), "{}", response.body);
}

#[tokio::test]
async fn a_link_on_a_folder_shows_it_live_as_a_site_and_as_one_document_and_nothing_else() {
    let server = TestServer::start().await;
    let h = handbook(&server).await;
    let link = share(&h.ada, json!({"area_id": h.area, "entry_id": h.guides})).await;

    let home = get(&server, &link, None).await;
    assert_eq!(home.status, 200, "{}", home.body);
    assert_not_indexed(&home);
    assert!(home.body.contains("<h1>Guides</h1>") && home.body.contains(&format!("href=\"{link}/p/{}\"", h.install)), "{}", home.body);
    for left_out in ["Welcome", "HR", "Salaries"] {
        assert!(!home.body.contains(left_out), "{left_out} is shown: {}", home.body);
    }

    let page = get(&server, &format!("{link}/p/{}", h.install), None).await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert_not_indexed(&page);
    assert!(page.body.contains("<p>Run the binary.</p>"), "{}", page.body);
    assert!(page.body.contains(&format!("src=\"{link}/attachments/{}\"", h.inside)), "{}", page.body);
    // A Page link to the Subtree left out shows no title and leads nowhere.
    assert!(!page.body.contains(&h.salaries), "{}", page.body);

    // Live: an edit shows on the next visit.
    h.ada.call("replace_page", json!({"page_id": h.install, "markdown": "Run the new binary."})).await;
    let page = get(&server, &format!("{link}/p/{}", h.install), None).await;
    assert!(page.body.contains("<p>Run the new binary.</p>"), "{}", page.body);

    let document = get(&server, &format!("{link}/document"), None).await;
    assert_eq!(document.status, 200, "{}", document.body);
    assert_not_indexed(&document);
    assert!(document.body.contains(&format!("href=\"#p-{}\"", h.install)), "a table of contents: {}", document.body);
    assert!(document.body.contains(&format!("id=\"p-{}\"", h.install)) && document.body.contains("Run the new binary."), "{}", document.body);
    assert!(!document.body.contains("Salaries") && !document.body.contains("Welcome"), "{}", document.body);

    let hidden = get(&server, &format!("{link}/p/{}", h.salaries), None).await;
    assert_eq!(hidden.status, 404);
    assert_not_indexed(&hidden);
}

#[tokio::test]
async fn attachments_search_and_the_pdf_reach_exactly_what_the_link_shows() {
    let server = TestServer::start().await;
    let h = handbook(&server).await;
    let link = share(&h.ada, json!({"area_id": h.area, "entry_id": h.guides})).await;

    let file = get(&server, &format!("{link}/attachments/{}", h.inside), None).await;
    assert_eq!((file.status, file.body.as_str()), (200, "hello"));
    assert_eq!(file.header("X-Robots-Tag"), Some("noindex, nofollow"));
    assert_eq!(get(&server, &format!("{link}/attachments/{}", h.outside), None).await.status, 404);
    // The link opens nothing outside its own addresses.
    assert_eq!(get(&server, &format!("/api/attachments/{}", h.inside), None).await.status, 401);

    // What the link shows does not wait for the search index, which may
    // still hold Salaries under the Grants it had before its Folder got
    // Grants of its own.
    let early = get(&server, &format!("{link}/search?q=salaries"), None).await;
    assert!(!early.body.contains(&h.salaries), "{}", early.body);
    // The index takes in new content within a second or two, and longer on
    // a busy machine.
    let mut found = String::new();
    for _ in 0..600 {
        found = get(&server, &format!("{link}/search?q=binary"), None).await.body;
        if found.contains(&format!("{link}/p/{}", h.install)) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(found.contains(&format!("href=\"{link}/p/{}\"", h.install)), "Install's content never reached the index: {found}");
    let found = get(&server, &format!("{link}/search?q=install"), None).await.body;
    assert!(found.contains(&format!("href=\"{link}/p/{}\"", h.install)), "{found}");
    let none = get(&server, &format!("{link}/search?q=salaries"), None).await;
    assert!(!none.body.contains(&h.salaries), "{}", none.body);

    let pdf = get(&server, &format!("{link}/pdf"), None).await;
    assert_eq!((pdf.status, pdf.header("Content-Type")), (200, Some("application/pdf")));
    assert_eq!(pdf.header("Content-Disposition"), Some("attachment; filename*=UTF-8''Guides.pdf"));
}

#[tokio::test]
async fn a_password_is_asked_once_per_browser_and_wrong_ones_are_limited() {
    let server = TestServer::start().await;
    let h = handbook(&server).await;
    let link = share(&h.ada, json!({"area_id": h.area, "password": "correct horse"})).await;

    let asked = get(&server, &link, None).await;
    assert_eq!(asked.status, 401);
    assert_not_indexed(&asked);
    assert!(asked.body.contains("type=\"password\"") && !asked.body.contains("Guides"), "{}", asked.body);
    assert!(asked.body.contains("autocomplete=\"current-password\""), "{}", asked.body);
    assert!(asked.body.contains(&format!("<script src=\"{link}/show-password.js\" defer></script>")), "{}", asked.body);
    assert!(asked.header("Content-Security-Policy").unwrap().contains("script-src 'self'"));
    let script = get(&server, &format!("{link}/show-password.js"), None).await;
    assert_eq!((script.status, script.header("Content-Type")), (200, Some("text/javascript; charset=utf-8")));
    assert!(script.body.contains("aria-pressed"), "{}", script.body);
    assert_eq!(get(&server, &format!("{link}/attachments/{}", h.inside), None).await.status, 404);

    let unlock = |password: &'static str| {
        let path = format!("{link}/unlock");
        let addr = server.addr();
        async move {
            let body = format!("password={}", password.replace(' ', "+"));
            http::request(addr, "POST", &path, &[("Content-Type", "application/x-www-form-urlencoded")], &body).await
        }
    };
    let wrong = unlock("wrong horse").await;
    assert_eq!(wrong.status, 403);
    assert!(wrong.body.contains("This password is not right. Try again."), "{}", wrong.body);

    let right = unlock("correct horse").await;
    assert_eq!((right.status, right.header("Location")), (303, Some(link.as_str())));
    let set = right.header("Set-Cookie").unwrap();
    assert!(set.contains(&format!("Path={link}")) && set.contains("HttpOnly"), "{set}");
    let cookie = set.split(';').next().unwrap();
    let home = get(&server, &link, Some(cookie)).await;
    assert_eq!(home.status, 200, "{}", home.body);
    assert!(home.body.contains("Guides"), "{}", home.body);
    assert!(!home.body.contains("show-password.js"), "{}", home.body);

    for _ in 0..4 {
        unlock("wrong horse").await;
    }
    let limited = unlock("correct horse").await;
    assert!(limited.body.contains("Too many attempts failed."), "{}", limited.body);
}

#[tokio::test]
async fn a_revoked_or_unknown_link_says_it_no_longer_works() {
    let server = TestServer::start().await;
    let h = handbook(&server).await;
    let link = share(&h.ada, json!({"area_id": h.area})).await;
    let id = h.ada.call("list_share_links", json!({"area_id": h.area})).await["links"][0]["id"].clone();
    h.ada.call("revoke_share_link", json!({"id": id})).await;

    for path in [link.clone(), format!("{link}/p/{}", h.install), "/s/made-up".to_string()] {
        let closed = get(&server, &path, None).await;
        assert_eq!(closed.status, 404, "{path}");
        assert_not_indexed(&closed);
        assert!(closed.body.contains("This link no longer works."), "{}", closed.body);
    }
}

#[tokio::test]
async fn a_link_in_a_public_turtle_stays_out_of_search_engines() {
    let server = TestServer::start_public(None).await;
    let h = handbook(&server).await;
    let link = share(&h.ada, json!({"area_id": h.area})).await;
    assert_not_indexed(&get(&server, &link, None).await);
    let sitemap = get(&server, "/sitemap.xml", None).await;
    assert!(sitemap.body.contains("/a/") && !sitemap.body.contains("/s/"), "{}", sitemap.body);
}

#[tokio::test]
async fn a_pages_markdown_file_is_read_through_the_link_with_its_links_kept_inside_it() {
    let server = TestServer::start().await;
    let h = handbook(&server).await;
    let upgrade = h.ada.call("create_page", json!({"area_id": h.area, "parent_id": h.guides, "title": "Upgrade"})).await["id"].as_str().unwrap().to_string();
    let markdown = format!("Run the binary.\n\n![Diagram](/api/attachments/{})\n\nThen [](turtle:{upgrade}). See [](turtle:{}).\n", h.inside, h.salaries);
    h.ada.call("replace_page", json!({"page_id": h.install, "markdown": markdown})).await;
    let link = share(&h.ada, json!({"area_id": h.area, "entry_id": h.guides})).await;

    let file = get(&server, &format!("{link}/p/{}.md", h.install), None).await;
    assert_eq!(file.status, 200, "{}", file.body);
    assert_eq!(file.header("Content-Type"), Some("text/markdown; charset=utf-8"));
    assert_eq!(file.header("X-Robots-Tag"), Some("noindex, nofollow"));
    assert!(file.body.starts_with("# Install\n"), "{}", file.body);
    assert!(file.body.contains(&format!("{link}/p/{}\n", h.install)), "its source is the link's address of it: {}", file.body);
    assert!(file.body.contains(&format!("[Upgrade](<http://{}", server.addr())) && file.body.contains(&format!("{link}/p/{upgrade}.md>)")), "{}", file.body);
    assert!(file.body.contains(&format!("{link}/attachments/{}>)", h.inside)), "{}", file.body);
    assert!(!file.body.contains(&h.salaries) && !file.body.contains("Salaries"), "{}", file.body);

    assert_eq!(get(&server, &format!("{link}/p/{}.md", h.salaries), None).await.status, 404);

    let id = h.ada.call("list_share_links", json!({"area_id": h.area})).await["links"][0]["id"].clone();
    h.ada.call("revoke_share_link", json!({"id": id})).await;
    assert_eq!(get(&server, &format!("{link}/p/{}.md", h.install), None).await.status, 404);
}

#[tokio::test]
async fn behind_a_password_the_markdown_file_waits_for_it_and_the_menu_offers_no_assistant() {
    let server = TestServer::start().await;
    let h = handbook(&server).await;
    let open = share(&h.ada, json!({"area_id": h.area, "entry_id": h.guides})).await;
    let locked = share(&h.ada, json!({"area_id": h.area, "entry_id": h.guides, "password": "correct horse"})).await;

    let page = get(&server, &format!("{open}/p/{}", h.install), None).await;
    assert!(page.body.contains("<summary>Copy page</summary>"), "{}", page.body);
    for entry in ["Copy as Markdown", "Copy Markdown address", "View as Markdown", "Open in ChatGPT", "Open in Claude"] {
        assert!(page.body.contains(entry), "{entry} is missing: {}", page.body);
    }
    assert!(page.body.contains(&format!("{open}/copy-page.js")), "{}", page.body);
    assert!(page.header("Content-Security-Policy").unwrap().contains("script-src 'self'"));
    let script = get(&server, &format!("{open}/copy-page.js"), None).await;
    assert_eq!((script.status, script.header("Content-Type")), (200, Some("text/javascript; charset=utf-8")));

    assert_eq!(get(&server, &format!("{locked}/p/{}.md", h.install), None).await.status, 404);
    let path = format!("{locked}/unlock");
    let right = http::request(server.addr(), "POST", &path, &[("Content-Type", "application/x-www-form-urlencoded")], "password=correct+horse").await;
    let cookie = right.header("Set-Cookie").unwrap().split(';').next().unwrap().to_string();
    let file = get(&server, &format!("{locked}/p/{}.md", h.install), Some(&cookie)).await;
    assert_eq!(file.status, 200, "{}", file.body);
    let page = get(&server, &format!("{locked}/p/{}", h.install), Some(&cookie)).await;
    assert!(page.body.contains("Copy as Markdown") && page.body.contains("View as Markdown"), "{}", page.body);
    assert!(!page.body.contains("Open in ChatGPT") && !page.body.contains("Open in Claude"), "{}", page.body);
}
