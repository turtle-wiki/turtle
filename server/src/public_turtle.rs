//! A Public Turtle (ADR-0015): readable by anyone without an account, and
//! found by search engines. Besides the setting, this is what search
//! engines get: a Page's or Area's own address answered with the web app
//! with the content written into it, `/sitemap.xml` and `/robots.txt`; and
//! what LLMs get: `/llms.txt` and `/llms-full.txt`. Besides, in any Turtle,
//! a Page's Markdown file at its address with `.md` appended, to whoever
//! may read the Page.
//! What anyone may read is decided in `ops::public`; this only writes it.

use crate::ops::public::{self, encoded, readable_address, PublicArea, PublicPage};
use crate::ops::tree::{Entry, Kind};
use crate::ops::{Core, OpError};
use crate::web_app::{self, File};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use std::fmt::Write as _;
use std::sync::Arc;

/// What every handler here needs: what to read, and the web app to write into.
#[derive(Clone)]
struct Published {
    core: Arc<Core>,
    files: &'static [File],
}

/// The addresses search engines are given something at. In a Turtle that is
/// not public, or that is a Demo, a Page's or Area's address is answered
/// with the web app as it is, and there is no sitemap.
pub fn router(core: Arc<Core>, files: &'static [File]) -> Router {
    Router::new()
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
        .route("/llms.txt", get(llms_index))
        .route("/llms-full.txt", get(llms_full))
        .route("/p/{id}", get(page))
        .route("/p/{id}/{title}", get(page_titled))
        .route("/a/{id}", get(area))
        .route("/a/{id}/{name}", get(area_titled))
        .with_state(Published { core, files })
}


/// Reads `TURTLE_PUBLIC`: `true` makes this a Public Turtle, unset or
/// `false` does not. Anything else is a mistake, which stops Turtle rather
/// than leave a Turtle meant to be public closed, or the other way round.
pub fn from_setting(value: Option<&str>) -> anyhow::Result<bool> {
    match value.map(str::trim) {
        None | Some("" | "false") => Ok(false),
        Some("true") => Ok(true),
        Some(other) => anyhow::bail!("TURTLE_PUBLIC must be true or false, not {other:?}"),
    }
}

/// Admits crawlers to the Pages and Areas of a Public Turtle and nowhere
/// else; refuses them everything anywhere else.
async fn robots(State(published): State<Published>, headers: HeaderMap) -> Response {
    let text = if public::indexed(&published.core) {
        let base = base_address(&published.core, &headers);
        format!(
            "User-agent: *\nAllow: /p/\nAllow: /a/\nAllow: /llms.txt\nAllow: /llms-full.txt\nDisallow: /api/\nDisallow: /ws/\nDisallow: /mcp\nDisallow: /oauth/\nDisallow: /oidc/\nDisallow: /search\nDisallow: /settings/\nDisallow: /sign-in\nDisallow: /forgot-password\nDisallow: /setup\nDisallow: /join/\nDisallow: /reset-password/\nDisallow: /authorize\nDisallow: /healthz\n\nSitemap: {base}/sitemap.xml\n"
        )
    } else {
        "User-agent: *\nDisallow: /\n".to_string()
    };
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], text).into_response()
}

async fn sitemap(State(published): State<Published>, headers: HeaderMap) -> Response {
    if !public::indexed(&published.core) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let core = published.core.clone();
    let listed = match tokio::task::spawn_blocking(move || public::sitemap(&core)).await {
        Ok(Ok(listed)) => listed,
        Ok(Err(error)) => return crate::http_api::error_response(error),
        Err(error) => return crate::http_api::error_response(OpError::Internal(error.into())),
    };
    let base = base_address(&published.core, &headers);
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for entry in listed {
        let path = if entry.area { readable_address('a', &entry.id, &entry.title) } else { readable_address('p', &entry.id, &entry.title) };
        let _ = writeln!(
            xml,
            "  <url><loc>{}</loc><lastmod>{}</lastmod></url>",
            escaped(&format!("{base}{path}")),
            date_of(entry.changed_at)
        );
    }
    xml.push_str("</urlset>\n");
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], xml).into_response()
}

/// The list of every Page anyone may read, for LLMs, in a Public Turtle
/// that is not a Demo. It is headed with the host this Turtle is reached at,
/// which is what names a Turtle.
async fn llms_index(State(published): State<Published>, headers: HeaderMap) -> Response {
    let base = base_address(&published.core, &headers);
    let name = base.split_once("://").map_or(base.as_str(), |(_, host)| host).to_string();
    text_file(&published, move |core| public::llms_index(core, &name, &base)).await
}

/// Every Page anyone may read, each as its Markdown file, for LLMs.
async fn llms_full(State(published): State<Published>, headers: HeaderMap) -> Response {
    let base = base_address(&published.core, &headers);
    text_file(&published, move |core| public::llms_full(core, &base)).await
}

async fn text_file(published: &Published, make: impl FnOnce(&Core) -> Result<String, OpError> + Send + 'static) -> Response {
    let core = published.core.clone();
    match tokio::task::spawn_blocking(move || make(&core)).await {
        Ok(Ok(text)) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], text).into_response(),
        Ok(Err(error)) => crate::http_api::error_response(error),
        Err(error) => crate::http_api::error_response(OpError::Internal(error.into())),
    }
}

async fn page(State(published): State<Published>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    if let Some(id) = id.strip_suffix(MARKDOWN_FILE) {
        return markdown_file(&published, id.to_string(), headers).await;
    }
    page_titled(State(published), Path((id, String::new())), headers).await
}

async fn page_titled(State(published): State<Published>, Path((id, title)): Path<(String, String)>, headers: HeaderMap) -> Response {
    if title.ends_with(MARKDOWN_FILE) {
        return markdown_file(&published, id, headers).await;
    }
    if !public::indexed(&published.core) {
        return web_app::shell(published.files, &headers);
    }
    let core = published.core.clone();
    match tokio::task::spawn_blocking(move || public::page(&core, &id)).await {
        Ok(Ok(page)) => written(&published, &headers, &page_html(&page)),
        // A Page anyone may not read gets the web app as it is, which says so.
        _ => web_app::shell(published.files, &headers),
    }
}

/// What a Page's address ends with to give its Markdown file instead.
const MARKDOWN_FILE: &str = ".md";

/// A Page's Markdown file, in any Turtle, to whoever may read the Page:
/// someone signed in, or anyone in a Public Turtle. Refused like the API
/// refuses, except that nobody signed in gets 401.
async fn markdown_file(published: &Published, id: String, headers: HeaderMap) -> Response {
    let core = published.core.clone();
    let base = base_address(&core, &headers);
    let made = tokio::task::spawn_blocking(move || {
        let principal = crate::http_api::principal(&core, &headers)?;
        let file = public::page_file(&core, &principal, &id, &public::Addresses::Turtle { base: &base });
        Ok::<_, crate::http_api::Refusal>(file.map_err(|error| (principal.is_anonymous(), error)))
    })
    .await;
    match made {
        Ok(Ok(Ok(file))) => (
            [(header::CONTENT_TYPE, "text/markdown; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")],
            file,
        )
            .into_response(),
        Ok(Ok(Err((true, OpError::NotPermitted(message))))) => (StatusCode::UNAUTHORIZED, message).into_response(),
        Ok(Ok(Err((_, error)))) => crate::http_api::error_response(error),
        Ok(Err(refused)) => refused.into_response(),
        Err(error) => crate::http_api::error_response(OpError::Internal(error.into())),
    }
}

async fn area(State(published): State<Published>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    area_titled(State(published), Path((id, String::new())), headers).await
}

async fn area_titled(State(published): State<Published>, Path((id, _)): Path<(String, String)>, headers: HeaderMap) -> Response {
    if !public::indexed(&published.core) {
        return web_app::shell(published.files, &headers);
    }
    let core = published.core.clone();
    match tokio::task::spawn_blocking(move || public::area(&core, &id)).await {
        Ok(Ok(area)) => written(&published, &headers, &area_html(&area)),
        _ => web_app::shell(published.files, &headers),
    }
}

/// What is written into the web app's page for one Page or Area.
struct Written {
    title: String,
    description: String,
    /// The address under the root, as the web app corrects it to.
    path: String,
    /// The content, as HTML.
    body: String,
    /// Whether it has a Markdown file, at its address with `.md` appended:
    /// a Page has, an Area not.
    markdown_file: bool,
}

/// A page to write into when Turtle was built without the web app, as a
/// debug build may be: search engines still get the content.
const WITHOUT_WEB_APP: &str = "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"utf-8\" />\n    <title>Turtle</title>\n  </head>\n  <body>\n    <div id=\"app\"></div>\n  </body>\n</html>\n";

/// The web app with the title, description, canonical address and content
/// written into it. The web app replaces the content as it starts.
fn written(published: &Published, headers: &HeaderMap, written: &Written) -> Response {
    let shell = web_app::shell_html(published.files).unwrap_or_else(|| WITHOUT_WEB_APP.to_string());
    let canonical = format!("{}{}", base_address(&published.core, headers), written.path);
    let mut head = format!(
        "<title>{} · Turtle</title>\n    <meta name=\"description\" content=\"{}\" />\n    <link rel=\"canonical\" href=\"{}\" />",
        escaped(&written.title),
        escaped(&written.description),
        escaped(&canonical)
    );
    if written.markdown_file {
        let _ = write!(head, "\n    <link rel=\"alternate\" type=\"text/markdown\" href=\"{}{MARKDOWN_FILE}\" />", escaped(&canonical));
    }
    let html = shell
        .replacen("<title>Turtle</title>", &head, 1)
        .replacen("<div id=\"app\"></div>", &format!("<div id=\"app\">{}</div>", written.body), 1);
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")],
        html,
    )
        .into_response()
}

fn page_html(page: &PublicPage) -> Written {
    let mut body = String::from("<main>");
    let area = readable_address('a', &page.area.id, &page.area.name);
    let _ = write!(body, "<nav><a href=\"{}\">{}</a></nav>", escaped(&area), escaped(&page.area.name));
    let _ = write!(body, "<article><h1>{}</h1>{}</article>", escaped(&page.title), content_html(&page.markdown));
    if !page.beneath.is_empty() {
        body.push_str("<nav aria-label=\"Beneath this Page\">");
        entries_html(&page.beneath, &mut body);
        body.push_str("</nav>");
    }
    body.push_str("</main>");
    Written {
        title: page.title.clone(),
        description: page.description.clone(),
        path: readable_address('p', &page.id, &page.title),
        body,
        markdown_file: true,
    }
}

fn area_html(area: &PublicArea) -> Written {
    let mut body = format!("<main><h1>{}</h1>", escaped(&area.area.name));
    if !area.entries.is_empty() {
        body.push_str("<nav aria-label=\"Pages\">");
        entries_html(&area.entries, &mut body);
        body.push_str("</nav>");
    }
    body.push_str("</main>");
    let top: Vec<&str> = area.entries.iter().map(|entry| entry.title.as_str()).collect();
    let description = if top.is_empty() { String::new() } else { format!("{}: {}", area.area.name, top.join(", ")) };
    Written {
        title: area.area.name.clone(),
        description,
        path: readable_address('a', &area.area.id, &area.area.name),
        body,
        markdown_file: false,
    }
}

/// A tree as nested lists: a Page as a link to it, a Folder by its title.
fn entries_html(entries: &[Entry], into: &mut String) {
    into.push_str("<ul>");
    for entry in entries {
        into.push_str("<li>");
        match entry.kind {
            Kind::Page => {
                let _ = write!(into, "<a href=\"{}\">{}</a>", escaped(&readable_address('p', &entry.id, &entry.title)), escaped(&entry.title));
            }
            Kind::Folder => into.push_str(&escaped(&entry.title)),
        }
        if !entry.children.is_empty() {
            entries_html(&entry.children, into);
        }
        into.push_str("</li>");
    }
    into.push_str("</ul>");
}

/// A Page's Markdown as HTML. HTML in the Markdown is shown as text, as
/// the editor shows it. A Page link becomes a link to the Page, or nothing
/// when it has no title, which is when anyone may not read that Page; a
/// Mention shows the name alone, with no link to a Profile.
fn content_html(markdown: &str) -> String {
    content_html_with(markdown, &|page_id| format!("/p/{}", encoded(page_id)), &|url| url.to_string(), 0)
}

/// A Page's Markdown as HTML, as `content_html` writes it, with each Page
/// link going where `page_address` says and each other address, such as an
/// image's, rewritten by `address`, and each heading `deeper` levels down,
/// to stand beneath the title it is written under; none goes below the sixth.
pub(crate) fn content_html_with(
    markdown: &str,
    page_address: &dyn Fn(&str) -> String,
    address: &dyn Fn(&str) -> String,
    deeper: usize,
) -> String {
    use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd};
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut events: Vec<Event> = Vec::new();
    // The Page link being read, with what it says so far.
    let mut page_link: Option<(Event, Vec<Event>)> = None;
    let mut in_mention = false;
    for event in Parser::new_ext(markdown, options) {
        let event = match event {
            Event::Html(html) | Event::InlineHtml(html) => Event::Text(html),
            other => other,
        };
        let event = match event {
            Event::Start(Tag::Heading { level, id, classes, attrs }) => Event::Start(Tag::Heading { level: deepened(level, deeper), id, classes, attrs }),
            Event::End(TagEnd::Heading(level)) => Event::End(TagEnd::Heading(deepened(level, deeper))),
            other => other,
        };
        match event {
            Event::Start(Tag::Link { dest_url, .. }) if dest_url.starts_with(crate::model::MEMBER_ADDRESS_SCHEME) => in_mention = true,
            Event::End(TagEnd::Link) if in_mention => in_mention = false,
            Event::Start(Tag::Link { link_type, dest_url, title, id }) if dest_url.starts_with(crate::model::PAGE_ADDRESS_SCHEME) => {
                let page_id = &dest_url[crate::model::PAGE_ADDRESS_SCHEME.len()..];
                let dest_url = CowStr::from(page_address(page_id));
                page_link = Some((Event::Start(Tag::Link { link_type, dest_url, title, id }), Vec::new()));
            }
            Event::Start(tag @ (Tag::Link { .. } | Tag::Image { .. })) => {
                let start = Event::Start(match tag {
                    Tag::Link { link_type, dest_url, title, id } => Tag::Link { link_type, dest_url: CowStr::from(address(&dest_url)), title, id },
                    Tag::Image { link_type, dest_url, title, id } => Tag::Image { link_type, dest_url: CowStr::from(address(&dest_url)), title, id },
                    other => other,
                });
                match &mut page_link {
                    Some((_, inside)) => inside.push(start),
                    None => events.push(start),
                }
            }
            Event::End(TagEnd::Link) if page_link.is_some() => {
                let (start, inside) = page_link.take().unwrap();
                if !inside.is_empty() {
                    events.push(start);
                    events.extend(inside);
                    events.push(Event::End(TagEnd::Link));
                }
            }
            other => match &mut page_link {
                Some((_, inside)) => inside.push(other),
                None => events.push(other),
            },
        }
    }
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events.into_iter());
    html
}

/// A heading level `deeper` levels down, at most the sixth.
fn deepened(level: pulldown_cmark::HeadingLevel, deeper: usize) -> pulldown_cmark::HeadingLevel {
    use pulldown_cmark::HeadingLevel::{H1, H2, H3, H4, H5, H6};
    let levels = [H1, H2, H3, H4, H5, H6];
    let at = levels.iter().position(|known| *known == level).unwrap_or(0);
    levels[(at + deeper).min(5)]
}

/// Text as HTML and XML hold it, in content and in quoted attributes.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Where this Turtle is reached: its public URL, or else the host the
/// request was sent to.
pub(crate) fn base_address(core: &Core, headers: &HeaderMap) -> String {
    if let Some(url) = core.public_url() {
        return url.as_str().to_string();
    }
    let host = headers.get(header::HOST).and_then(|host| host.to_str().ok()).unwrap_or("localhost");
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|proto| proto.to_str().ok())
        .filter(|proto| *proto == "https")
        .unwrap_or("http");
    format!("{scheme}://{host}")
}

/// The day of a time in seconds since the Unix epoch, as YYYY-MM-DD in UTC.
fn date_of(seconds: i64) -> String {
    // Howard Hinnant's days-to-civil algorithm.
    let days = seconds.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_true_makes_a_turtle_public_and_only_true_or_false_is_accepted() {
        assert!(!from_setting(None).unwrap());
        assert!(!from_setting(Some("")).unwrap());
        assert!(!from_setting(Some("false")).unwrap());
        assert!(from_setting(Some("true")).unwrap());
        assert!(from_setting(Some(" true ")).unwrap());
        for wrong in ["yes", "1", "TRUE", "on"] {
            let refused = from_setting(Some(wrong)).unwrap_err().to_string();
            assert!(refused.contains("TURTLE_PUBLIC"), "{wrong}: {refused}");
        }
    }

    #[test]
    fn content_is_written_as_html_with_html_in_it_shown_as_text() {
        let html = content_html("# Steps\n\nRun **it** <script>alert(1)</script>\n\n<b>bold</b>\n");
        assert_eq!(
            html,
            "<h1>Steps</h1>\n<p>Run <strong>it</strong> &lt;script&gt;alert(1)&lt;/script&gt;</p>\n<p>&lt;b&gt;bold&lt;/b&gt;</p>\n"
        );
    }

    #[test]
    fn a_page_link_links_to_the_page_or_is_left_out_and_a_mention_is_a_name_alone() {
        let html = content_html(
            "See [Install](turtle:0123456789abcdef0123456789abcdef), [](turtle:fedcba9876543210fedcba9876543210) and [@Grace Hopper](turtle:member/member-grace).",
        );
        assert_eq!(html, "<p>See <a href=\"/p/0123456789abcdef0123456789abcdef\">Install</a>,  and @Grace Hopper.</p>\n");
    }

    #[test]
    fn an_address_is_written_as_the_web_app_writes_it() {
        assert_eq!(readable_address('p', "8f2c", "Release Notes 2.0!"), "/p/8f2c/release-notes-2-0");
        assert_eq!(readable_address('a', "a1", "Über uns"), "/a/a1/%C3%BCber-uns");
        assert_eq!(readable_address('p', "8f2c", "?!"), "/p/8f2c");
    }

    #[tokio::test]
    async fn a_build_without_the_web_app_still_gives_search_engines_a_page() {
        use crate::ops::testing::{fresh, member};
        use tower::ServiceExt;
        let mut core = fresh();
        core.core.set_public(true);
        let grace = member(&core, "Grace", false);
        let area = crate::ops::areas::create_area(&core, &grace, crate::ops::areas::NewArea { name: "Handbook".into() }).unwrap().output;
        let entry = crate::ops::tree::NewEntry { area_id: area.id, parent_id: None, title: "Install".into() };
        let page = crate::ops::tree::create_page(&core, &grace, crate::ops::tree::NewPage::with_markdown(entry, Some("Run it.".into()))).unwrap().output;
        let shared = core.shared();

        let request = axum::http::Request::builder().uri(format!("/p/{}", page.id)).body(axum::body::Body::empty()).unwrap();
        let response = router(shared.core.clone(), &[]).oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains("<title>Install · Turtle</title>") && html.contains("<p>Run it.</p>"), "{html}");
    }

    #[test]
    fn a_time_is_dated_in_utc() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(1_700_000_000), "2023-11-14");
        assert_eq!(date_of(951_782_400), "2000-02-29");
    }
}
