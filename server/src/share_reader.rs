//! What someone given a Share Link reads at its address, `/s/` and its
//! secret: the shared Area or Subtree as a site, or as one document with a
//! table of contents, its search, its Attachments, a PDF of it and each
//! Page's Markdown file, all as plain HTML that needs no account. Only the
//! two copy entries of a Page's "Copy page" menu and the button that shows
//! a typed password need a script, which the page loads from its own
//! address. A password, if the link has one, is entered once per browser.
//! Search engines are told to keep out of all of it, also in a Public
//! Turtle. What the link shows is decided in `ops::share_links` and the read
//! operations; this only writes it.

use crate::ops::public::{self, encoded, Addresses};
use crate::ops::share_links::{self, Opened, SharedSite};
use crate::ops::tree::{Entry, Kind};
use crate::ops::{self, Core, OpError, Principal};
use crate::public_turtle::{content_html_with, escaped};
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Form, Router};
use base64::Engine;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::Arc;

/// The cookie that keeps a link unlocked in a browser once its password was
/// entered. It is sent only to that link's own addresses.
const UNLOCKED_COOKIE: &str = "turtle_share";

/// How long a browser stays unlocked, unless the password changes first.
const UNLOCKED_FOR: i64 = 365 * 24 * 60 * 60;

#[derive(Clone)]
struct Shared {
    core: Arc<Core>,
    /// The header a reverse proxy passes the client's address on in, which
    /// wrong passwords are counted by.
    client_address_header: Option<HeaderName>,
}

pub fn router(core: Arc<Core>, client_address_header: Option<HeaderName>) -> Router {
    Router::new()
        .route("/s/{secret}", get(home))
        .route("/s/{secret}/p/{page}", get(page))
        .route("/s/{secret}/document", get(document))
        .route("/s/{secret}/search", get(search))
        .route("/s/{secret}/pdf", get(pdf))
        .route("/s/{secret}/attachments/{id}", get(attachment))
        .route("/s/{secret}/unlock", post(unlock))
        .route("/s/{secret}/copy-page.js", get(copy_script))
        .route("/s/{secret}/show-password.js", get(show_password_script))
        .with_state(Shared { core, client_address_header })
}

/// Why a link's address answers with something else than what was asked.
enum Refused {
    /// The link does not work: unknown, revoked, expired, turned off, or its
    /// root is in the Trash.
    Closed,
    /// It wants its password first.
    Locked,
    Op(OpError),
}

impl From<OpError> for Refused {
    fn from(error: OpError) -> Self {
        Refused::Op(error)
    }
}

/// Does `act` as the reader of the link, off the async workers.
async fn as_reader<T: Send + 'static>(
    shared: &Shared,
    secret: String,
    headers: &HeaderMap,
    act: impl FnOnce(&Core, &Principal) -> Result<T, OpError> + Send + 'static,
) -> Result<T, Refused> {
    let core = shared.core.clone();
    let unlocked = cookie(headers, UNLOCKED_COOKIE);
    let outcome = tokio::task::spawn_blocking(move || {
        match share_links::open(&core, &secret, |_| unlocked.clone())? {
            Opened::Reading(reader) => act(&core, &reader).map_err(Refused::Op),
            Opened::Locked => Err(Refused::Locked),
            Opened::Closed => Err(Refused::Closed),
        }
    })
    .await;
    outcome.unwrap_or_else(|error| Err(Refused::Op(OpError::Internal(error.into()))))
}

/// The answer to a page of the link that could not be shown.
fn refused_page(secret: &str, refused: Refused) -> Response {
    match refused {
        Refused::Closed => message_page(StatusCode::NOT_FOUND, share_links::NO_LONGER_WORKS),
        Refused::Locked => password_page(secret, StatusCode::UNAUTHORIZED, None),
        Refused::Op(OpError::NotFound(_)) => message_page(StatusCode::NOT_FOUND, "This link shows no such Page."),
        Refused::Op(error) => internal(error),
    }
}

/// The answer to a file of the link that could not be given: nothing is
/// told of a locked link but that there is no such file.
fn refused_file(refused: Refused) -> Response {
    match refused {
        Refused::Op(error @ (OpError::Internal(_) | OpError::Conflict(_) | OpError::InvalidInput(_))) => internal(error),
        _ => with_reader_headers(StatusCode::NOT_FOUND.into_response()),
    }
}

fn internal(error: OpError) -> Response {
    if let OpError::Internal(cause) = &error {
        eprintln!("reading through a Share Link failed: {cause:#}");
    }
    message_page(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong inside Turtle. Try again later.")
}

async fn home(State(shared): State<Shared>, Path(secret): Path<String>, headers: HeaderMap) -> Response {
    let base = crate::public_turtle::base_address(&shared.core, &headers);
    let read = as_reader(&shared, secret.clone(), &headers, |core, reader| {
        let site = share_links::site(core, reader)?;
        let root = site.root_page.as_deref().map(|id| share_links::page(core, reader, id)).transpose()?;
        Ok((site, root))
    })
    .await;
    match read {
        Ok((site, Some(root))) => {
            let main = page_main(&secret, &base, &site, &root);
            site_page(&secret, &site, &root.title, Some(&root.id), &main)
        }
        Ok((site, None)) => {
            let mut main = format!("<h1>{}</h1>", escaped(&site.title));
            let beneath = site.root_entry().map_or(site.entries.as_slice(), |root| root.children.as_slice());
            if beneath.is_empty() {
                main.push_str("<p class=\"quiet\">Nothing is shared here yet.</p>");
            } else {
                entries_html(&secret, beneath, None, &mut main);
            }
            site_page(&secret, &site, &site.title, None, &main)
        }
        Err(refused) => refused_page(&secret, refused),
    }
}

async fn page(State(shared): State<Shared>, Path((secret, page_id)): Path<(String, String)>, headers: HeaderMap) -> Response {
    if let Some(page_id) = page_id.strip_suffix(".md") {
        return markdown_file(&shared, secret, page_id.to_string(), &headers).await;
    }
    let base = crate::public_turtle::base_address(&shared.core, &headers);
    let read = as_reader(&shared, secret.clone(), &headers, move |core, reader| {
        Ok((share_links::site(core, reader)?, share_links::page(core, reader, &page_id)?))
    })
    .await;
    match read {
        Ok((site, page)) => {
            let main = page_main(&secret, &base, &site, &page);
            site_page(&secret, &site, &page.title, Some(&page.id), &main)
        }
        Err(refused) => refused_page(&secret, refused),
    }
}

/// A Page's Markdown file as the link shows it: its Page links lead to the
/// Markdown files of the link's Pages, and one outside it is its text
/// alone. Refused, as any file, for a link that is locked, no longer works,
/// or does not show the Page.
async fn markdown_file(shared: &Shared, secret: String, page_id: String, headers: &HeaderMap) -> Response {
    let base = crate::public_turtle::base_address(&shared.core, headers);
    let asked = secret.clone();
    let read = as_reader(shared, secret, headers, move |core, reader| {
        public::page_file(core, reader, &page_id, &Addresses::ShareLink { base: &base, secret: &asked })
    })
    .await;
    match read {
        Ok(file) => with_reader_headers(([(header::CONTENT_TYPE, "text/markdown; charset=utf-8")], file).into_response()),
        Err(refused) => refused_file(refused),
    }
}

/// What makes the two copy entries of the "Copy page" menu work: copying
/// the Page's Markdown, read from its address, or that address. Each says
/// in the menu whether it worked. The same for every link.
async fn copy_script() -> Response {
    script(COPY_SCRIPT)
}

/// What gives the password form its button that shows what was typed. The
/// same for every link, so it tells nothing of a locked one.
async fn show_password_script() -> Response {
    script(SHOW_PASSWORD_SCRIPT)
}

fn script(source: &'static str) -> Response {
    with_reader_headers(([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], source).into_response())
}

async fn document(State(shared): State<Shared>, Path(secret): Path<String>, headers: HeaderMap) -> Response {
    let read = as_reader(&shared, secret.clone(), &headers, |core, reader| {
        let site = share_links::site(core, reader)?;
        let mut flat = Vec::new();
        flatten(&site.entries, 0, &mut flat);
        let mut parts = Vec::new();
        for (entry, depth) in flat {
            let markdown = match entry.kind {
                Kind::Page => Some(share_links::page(core, reader, &entry.id)?.markdown),
                Kind::Folder => None,
            };
            parts.push((entry.id.clone(), entry.title.clone(), depth, markdown));
        }
        Ok((site, parts))
    })
    .await;
    let (site, parts) = match read {
        Ok(read) => read,
        Err(refused) => return refused_page(&secret, refused),
    };
    let mut main = format!("<h1>{}</h1><nav class=\"toc\" aria-label=\"Contents\"><h2>Contents</h2>", escaped(&site.title));
    toc_html(&site.entries, &mut main);
    main.push_str("</nav>");
    for (id, title, depth, markdown) in parts {
        // Headings go no deeper than HTML has them.
        let level = (depth + 2).min(6);
        match markdown {
            None => {
                let _ = write!(main, "<h{level} class=\"folder\" id=\"f-{0}\">{1}</h{level}>", escaped(&id), escaped(&title));
            }
            Some(markdown) => {
                let content = content_html_with(&markdown, &|page_id| format!("#p-{}", encoded(page_id)), &|url| file_address(&secret, url), level);
                let _ = write!(main, "<section id=\"p-{0}\"><h{level}>{1}</h{level}>{content}</section>", escaped(&id), escaped(&title));
            }
        }
    }
    html_page(StatusCode::OK, &site.title, &site.title, Some(&secret), "", &main, View::Document, "", Some(&script_address(&secret, "copy-page.js")))
}

async fn search(
    State(shared): State<Shared>,
    Path(secret): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let words = query.get("q").map(|words| words.trim().to_string()).unwrap_or_default();
    let asked = words.clone();
    let read = as_reader(&shared, secret.clone(), &headers, move |core, reader| {
        let site = share_links::site(core, reader)?;
        if asked.is_empty() {
            return Ok((site, None));
        }
        let input = ops::search::SearchQuery { query: asked, area_id: None, limit: Some(50) };
        Ok((site, Some(ops::search::search(core, reader, input)?.output)))
    })
    .await;
    let (site, found) = match read {
        Ok(read) => read,
        Err(refused) => return refused_page(&secret, refused),
    };
    let mut main = String::from("<h1>Search</h1>");
    match found {
        None => main.push_str("<p class=\"quiet\">Enter words to look for in what this link shows.</p>"),
        Some(found) if found.results.is_empty() => {
            let _ = write!(main, "<p class=\"quiet\">No Page matches “{}”.</p>", escaped(&words));
        }
        Some(found) => {
            main.push_str("<ul class=\"results\">");
            for result in found.results {
                let _ = write!(main, "<li><a href=\"{}\">{}</a><p>", page_address(&secret, &result.page_id), escaped(&result.title));
                for piece in result.snippet {
                    if piece.highlighted {
                        let _ = write!(main, "<mark>{}</mark>", escaped(&piece.text));
                    } else {
                        main.push_str(&escaped(&piece.text));
                    }
                }
                main.push_str("</p></li>");
            }
            main.push_str("</ul>");
        }
    }
    reader_page(&secret, &site, "Search", None, &main, &words)
}

async fn pdf(State(shared): State<Shared>, Path(secret): Path<String>, headers: HeaderMap) -> Response {
    let read = as_reader(&shared, secret, &headers, |core, reader| {
        let site = share_links::site(core, reader)?;
        let entry_id = site.root_entry().map(|root| root.id.clone());
        let input = ops::pdf_export::ToExportPdf { area_id: site.area.id, entry_id, subtitle: None, pdf_style_id: None, include_subpages: None };
        Ok(ops::pdf_export::export_pdf(core, reader, input)?.output)
    })
    .await;
    let exported = match read {
        Ok(exported) => exported,
        Err(refused) => return refused_file(refused),
    };
    let content = match base64::engine::general_purpose::STANDARD.decode(&exported.content) {
        Ok(content) => content,
        Err(error) => return internal(OpError::Internal(error.into())),
    };
    let disposition = format!("attachment; filename*=UTF-8''{}", encoded(&exported.file_name));
    with_reader_headers(([(header::CONTENT_TYPE, "application/pdf".to_string()), (header::CONTENT_DISPOSITION, disposition)], content).into_response())
}

async fn attachment(State(shared): State<Shared>, Path((secret, id)): Path<(String, String)>, headers: HeaderMap) -> Response {
    let read = as_reader(&shared, secret, &headers, move |core, reader| ops::attachments::open_attachment(core, reader, &id)).await;
    let (attachment, content) = match read {
        Ok(opened) => opened,
        Err(refused) => return refused_file(refused),
    };
    // As the web app's own address gives an Attachment: only images are shown,
    // and nothing in a file runs as part of Turtle.
    let shown = if attachment.shown_as_image { "inline" } else { "attachment" };
    let disposition = format!("{shown}; filename*=UTF-8''{}", encoded(&attachment.name));
    let response = (
        [
            (header::CONTENT_TYPE, attachment.content_type),
            (header::CONTENT_DISPOSITION, disposition),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
            (header::CONTENT_SECURITY_POLICY, "sandbox".into()),
        ],
        content,
    )
        .into_response();
    with_reader_headers(response)
}

async fn unlock(
    State(shared): State<Shared>,
    Path(secret): Path<String>,
    connection: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let connected = connection.map(|Extension(ConnectInfo(address))| address.ip());
    let client = crate::http_api::client_address(shared.client_address_header.as_ref(), &headers).or(connected);
    let password = form.get("password").cloned().unwrap_or_default();
    let core = shared.core.clone();
    let asked = secret.clone();
    let outcome = tokio::task::spawn_blocking(move || share_links::unlock(&core, client, &asked, &password)).await;
    match outcome {
        Ok(Ok(unlocked)) => {
            let path = link_address(&secret);
            let mut response = (StatusCode::SEE_OTHER, [(header::LOCATION, path.clone())]).into_response();
            if let Some(proof) = unlocked.proof {
                let cookie = format!("{UNLOCKED_COOKIE}={proof}; Path={path}; HttpOnly; SameSite=Lax; Max-Age={UNLOCKED_FOR}");
                if let Ok(cookie) = HeaderValue::from_str(&cookie) {
                    response.headers_mut().insert(header::SET_COOKIE, cookie);
                }
            }
            with_reader_headers(response)
        }
        Ok(Err(OpError::NotFound(_))) => message_page(StatusCode::NOT_FOUND, share_links::NO_LONGER_WORKS),
        Ok(Err(OpError::NotPermitted(message))) => password_page(&secret, StatusCode::FORBIDDEN, Some(&message)),
        Ok(Err(error)) => internal(error),
        Err(error) => internal(OpError::Internal(error.into())),
    }
}

/// The value of a cookie the request carries, if any.
fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(found, _)| *found == name)
        .map(|(_, value)| value.to_string())
}

fn link_address(secret: &str) -> String {
    format!("/s/{}", encoded(secret))
}

/// Where a link answers with one of the reader's scripts, the same for
/// every link.
fn script_address(secret: &str, script: &str) -> String {
    format!("{}/{script}", link_address(secret))
}

fn page_address(secret: &str, page_id: &str) -> String {
    format!("{}/p/{}", link_address(secret), encoded(page_id))
}

/// An address in a Page's content as the link gives it: an Attachment by
/// the link's own address of it, anything else as it is.
fn file_address(secret: &str, url: &str) -> String {
    match url.strip_prefix("/api/attachments/") {
        Some(id) => format!("{}/attachments/{id}", link_address(secret)),
        None => url.to_string(),
    }
}

fn page_main(secret: &str, base: &str, site: &SharedSite, page: &share_links::SharedPage) -> String {
    // The Page's own headings stand beneath its title.
    let content = content_html_with(&page.markdown, &|page_id| page_address(secret, page_id), &|url| file_address(secret, url), 1);
    let menu = copy_page_menu(secret, base, site, page);
    format!("<article><div class=\"page-head\"><h1>{}</h1>{menu}</div>{content}</article>", escaped(&page.title))
}

/// The "Copy page" menu of a Page: copying its Markdown or the address of
/// it, and viewing it. Opening it in ChatGPT or Claude is offered only where
/// an assistant can read that address, which a password keeps it from.
/// The copy entries stay hidden until the script makes them work.
fn copy_page_menu(secret: &str, base: &str, site: &SharedSite, page: &share_links::SharedPage) -> String {
    let at = Addresses::ShareLink { base, secret };
    let address = at.markdown(&page.id, &page.title);
    let path = format!("{}.md", page_address(secret, &page.id));
    let mut menu = format!(
        "<details class=\"copy-page\"><summary>Copy page</summary><ul>\
         <li><button type=\"button\" data-copy=\"markdown\" data-path=\"{path}\" hidden>Copy as Markdown</button></li>\
         <li><button type=\"button\" data-copy=\"address\" data-address=\"{0}\" hidden>Copy Markdown address</button></li>\
         <li><a href=\"{path}\" target=\"_blank\" rel=\"noopener\">View as Markdown</a></li>",
        escaped(&address)
    );
    if !site.password {
        let prompt = encoded(&format!("Read {address} so I can ask questions about it."));
        let _ = write!(
            menu,
            "<li><a href=\"https://chatgpt.com/?q={prompt}\" target=\"_blank\" rel=\"noopener\">Open in ChatGPT</a></li>\
             <li><a href=\"https://claude.ai/new?q={prompt}\" target=\"_blank\" rel=\"noopener\">Open in Claude</a></li>"
        );
    }
    menu.push_str("</ul><p class=\"copied\" role=\"status\"></p></details>");
    menu
}

/// A tree as nested lists: a Page as a link to it, a Folder by its title;
/// the Page being read is marked.
fn entries_html(secret: &str, entries: &[Entry], current: Option<&str>, into: &mut String) {
    into.push_str("<ul>");
    for entry in entries {
        into.push_str("<li>");
        match entry.kind {
            Kind::Page => {
                let marked = if current == Some(entry.id.as_str()) { " aria-current=\"page\"" } else { "" };
                let _ = write!(into, "<a href=\"{}\"{marked}>{}</a>", page_address(secret, &entry.id), escaped(&entry.title));
            }
            Kind::Folder => {
                let _ = write!(into, "<span class=\"folder\">{}</span>", escaped(&entry.title));
            }
        }
        if !entry.children.is_empty() {
            entries_html(secret, &entry.children, current, into);
        }
        into.push_str("</li>");
    }
    into.push_str("</ul>");
}

/// The table of contents of the document: every Page and Folder, each a
/// link to where it begins.
fn toc_html(entries: &[Entry], into: &mut String) {
    into.push_str("<ol>");
    for entry in entries {
        let prefix = if entry.kind == Kind::Page { "p" } else { "f" };
        let _ = write!(into, "<li><a href=\"#{prefix}-{}\">{}</a>", encoded(&entry.id), escaped(&entry.title));
        if !entry.children.is_empty() {
            toc_html(&entry.children, into);
        }
        into.push_str("</li>");
    }
    into.push_str("</ol>");
}

fn flatten<'a>(entries: &'a [Entry], depth: usize, out: &mut Vec<(&'a Entry, usize)>) {
    for entry in entries {
        out.push((entry, depth));
        flatten(&entry.children, depth + 1, out);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Site,
    Document,
}

/// A page of the site view: the tree beside what is read, with the Page
/// being read marked in it, and `query` in the search field.
fn site_page(secret: &str, site: &SharedSite, title: &str, current: Option<&str>, main: &str) -> Response {
    reader_page(secret, site, title, current, main, "")
}

fn reader_page(secret: &str, site: &SharedSite, title: &str, current: Option<&str>, main: &str, query: &str) -> Response {
    let mut nav = String::from("<nav class=\"tree\" aria-label=\"Pages\">");
    entries_html(secret, &site.entries, current, &mut nav);
    nav.push_str("</nav>");
    html_page(StatusCode::OK, title, &site.title, Some(secret), &nav, main, View::Site, query, Some(&script_address(secret, "copy-page.js")))
}

/// The password form of a locked link, with what went wrong, if anything.
/// Its script adds the button that shows the password, so without script
/// the form works as it is and shows no button that does nothing.
fn password_page(secret: &str, status: StatusCode, problem: Option<&str>) -> Response {
    let mut main = String::from("<div class=\"lock\"><h1>This link has a password</h1><p>Enter the password you were given with the link.</p>");
    if let Some(problem) = problem {
        let _ = write!(main, "<p class=\"problem\" role=\"alert\">{}</p>", escaped(problem));
    }
    let _ = write!(
        main,
        "<form method=\"post\" action=\"{}/unlock\"><label for=\"password\">Password</label><div class=\"password\"><input id=\"password\" name=\"password\" type=\"password\" autocomplete=\"current-password\" required autofocus></div><button type=\"submit\">Open</button></form></div>",
        link_address(secret)
    );
    html_page(status, "Password", "Turtle", None, "", &main, View::Site, "", Some(&script_address(secret, "show-password.js")))
}

/// A page that only says something, such as that the link no longer works.
fn message_page(status: StatusCode, message: &str) -> Response {
    let main = format!("<div class=\"lock\"><h1>{}</h1><p>Ask whoever gave you the link for a new one.</p></div>", escaped(message));
    html_page(status, message, "Turtle", None, "", &main, View::Site, "", None)
}

/// A page of the reader; `script`, if any, is the address of one of the
/// reader's own scripts.
#[allow(clippy::too_many_arguments)]
fn html_page(
    status: StatusCode,
    title: &str,
    site_title: &str,
    secret: Option<&str>,
    nav: &str,
    main: &str,
    view: View,
    query: &str,
    script: Option<&str>,
) -> Response {
    let mut html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"robots\" content=\"noindex, nofollow\">\n<title>{}</title>\n<style>{STYLE}</style>\n{}</head>\n<body>\n",
        if title == site_title { escaped(title) } else { format!("{} · {}", escaped(title), escaped(site_title)) },
        script.map(|script| format!("<script src=\"{script}\" defer></script>\n")).unwrap_or_default()
    );
    if let Some(secret) = secret {
        let link = link_address(secret);
        let (site_current, document_current) = match view {
            View::Site => (" aria-current=\"page\"", ""),
            View::Document => ("", " aria-current=\"page\""),
        };
        let _ = writeln!(
            html,
            "<header><a class=\"title\" href=\"{link}\">{}</a><form role=\"search\" action=\"{link}/search\"><input type=\"search\" name=\"q\" value=\"{}\" placeholder=\"Search\" aria-label=\"Search what this link shows\"></form><nav class=\"views\" aria-label=\"How to read\"><a href=\"{link}\"{site_current}>Site</a><a href=\"{link}/document\"{document_current}>One document</a><a href=\"{link}/pdf\">PDF</a></nav></header>",
            escaped(site_title),
            escaped(query)
        );
    }
    let layout = if nav.is_empty() { "single" } else { "layout" };
    let _ = write!(html, "<div class=\"{layout}\">{nav}<main>{main}</main></div>\n</body>\n</html>\n");
    with_reader_headers((status, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response())
}

/// What every answer at a link's address carries: search engines keep out,
/// the address is not passed on to sites its Pages link to, nothing is
/// kept in a shared cache, and the page itself loads nothing from outside.
fn with_reader_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(HeaderName::from_static("x-robots-tag"), HeaderValue::from_static("noindex, nofollow"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.entry(header::CONTENT_SECURITY_POLICY).or_insert(HeaderValue::from_static(
        "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; script-src 'self'; connect-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
    ));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

/// How the reader looks, light or dark as the reader's system is.
const STYLE: &str = "
:root{--bg:#fbfaf7;--fg:#23252b;--muted:#6b6f78;--line:#e4e1da;--accent:#2f5f8a;--mark:#f6e7a6;--code:#f1efe9}
@media (prefers-color-scheme:dark){:root{--bg:#17181c;--fg:#e6e4df;--muted:#9a9ea7;--line:#2d2f36;--accent:#8fb8de;--mark:#5c4f17;--code:#22242a}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.6 system-ui,-apple-system,'Segoe UI',sans-serif}
a{color:var(--accent)}
header{display:flex;flex-wrap:wrap;gap:12px 20px;align-items:center;padding:12px 20px;border-bottom:1px solid var(--line)}
header .title{font-weight:600;color:var(--fg);text-decoration:none;margin-right:auto}
header input{font:inherit;padding:4px 10px;border:1px solid var(--line);border-radius:6px;background:transparent;color:inherit;width:14em;max-width:100%}
.views{display:flex;gap:14px}
.views a{text-decoration:none;color:var(--muted)}
.views a[aria-current]{color:var(--fg);font-weight:600}
.layout{display:grid;grid-template-columns:minmax(200px,260px) minmax(0,1fr);gap:32px;max-width:1120px;margin:0 auto;padding:24px 20px}
.single{max-width:780px;margin:0 auto;padding:24px 20px}
.tree ul{list-style:none;margin:0;padding-left:14px}
.tree>ul{padding-left:0}
.tree a{text-decoration:none;color:var(--fg)}
.tree a[aria-current]{color:var(--accent);font-weight:600}
.folder{color:var(--muted)}
main{min-width:0;max-width:760px}
main img{max-width:100%}
pre,code{background:var(--code);border-radius:4px;font-family:ui-monospace,'JetBrains Mono',monospace;font-size:.92em}
pre{padding:12px;overflow:auto}
code{padding:1px 4px}
pre code{padding:0}
table{border-collapse:collapse;display:block;overflow:auto}
td,th{border:1px solid var(--line);padding:6px 10px}
blockquote{margin:0;padding-left:14px;border-left:3px solid var(--line);color:var(--muted)}
mark{background:var(--mark);color:inherit}
.toc{border:1px solid var(--line);border-radius:8px;padding:8px 20px;margin-bottom:32px}
.toc ol{padding-left:18px}
section{margin-top:40px}
.results{list-style:none;padding:0}
.results li{margin-bottom:18px}
.results p{margin:2px 0;color:var(--muted)}
.quiet{color:var(--muted)}
.lock{max-width:420px;margin:12vh auto}
.lock input{display:block;width:100%;font:inherit;padding:8px 10px;border:1px solid var(--line);border-radius:6px;background:transparent;color:inherit}
.lock .password{display:flex;gap:8px;margin:6px 0 12px}
.lock button{font:inherit;padding:8px 16px;border:0;border-radius:6px;background:var(--accent);color:var(--bg);cursor:pointer}
.lock .password button{flex:none;padding:8px 12px;border:1px solid var(--line);background:transparent;color:var(--fg)}
.lock .password button[aria-pressed=true]{background:var(--code)}
.lock button:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
.problem{color:#b3261e}
.page-head{display:flex;flex-wrap:wrap;gap:8px 16px;align-items:baseline;justify-content:space-between}
.copy-page{position:relative;font-size:.92em}
.copy-page summary{cursor:pointer;color:var(--muted);list-style:none;padding:2px 10px;border:1px solid var(--line);border-radius:6px}
.copy-page ul{position:absolute;right:0;z-index:1;list-style:none;margin:4px 0 0;padding:6px 0;min-width:15em;background:var(--bg);border:1px solid var(--line);border-radius:8px}
.copy-page li a,.copy-page li button{display:block;width:100%;padding:4px 14px;text-align:left;font:inherit;color:var(--fg);background:none;border:0;text-decoration:none;cursor:pointer}
.copy-page li a:hover,.copy-page li button:hover{background:var(--code)}
.copied{margin:4px 0 0;color:var(--muted)}
.copied:empty{display:none}
@media (max-width:760px){.layout{grid-template-columns:1fr}.tree{border-bottom:1px solid var(--line);padding-bottom:12px}}
";

/// The script of the "Copy page" menu. Safari refuses to write to the
/// clipboard once a fetch has come between the click and the write, so
/// where the clipboard takes content still on its way, it is given it at
/// the click.
const COPY_SCRIPT: &str = r#"for (const button of document.querySelectorAll('[data-copy]')) {
  button.hidden = false
  button.addEventListener('click', async () => {
    const status = button.closest('.copy-page').querySelector('.copied')
    const markdown = button.dataset.copy === 'markdown'
    try {
      if (!markdown) {
        await navigator.clipboard.writeText(button.dataset.address)
      } else {
        const text = fetch(button.dataset.path).then(response => {
          if (!response.ok) throw new Error('The Markdown was answered with ' + response.status + '.')
          return response.text()
        })
        if (navigator.clipboard.write && typeof ClipboardItem !== 'undefined') {
          await navigator.clipboard.write([new ClipboardItem({ 'text/plain': text.then(made => new Blob([made], { type: 'text/plain' })) })])
        } else {
          await navigator.clipboard.writeText(await text)
        }
      }
      status.textContent = markdown ? 'Markdown copied.' : 'Markdown address copied.'
    } catch {
      status.textContent = markdown ? 'The Markdown could not be copied. Try again.' : 'The address could not be copied. Copy it from here: ' + button.dataset.address
    }
  })
}
"#;

/// The script of the password form: a button beside the password that shows
/// what was typed and hides it again, and hides it when the form is sent,
/// so the browser keeps it as a password.
const SHOW_PASSWORD_SCRIPT: &str = r#"const input = document.getElementById('password')
if (input) {
  const button = document.createElement('button')
  button.type = 'button'
  button.textContent = 'Show'
  button.title = 'Show password'
  button.setAttribute('aria-label', 'Show password')
  button.setAttribute('aria-controls', 'password')
  button.setAttribute('aria-pressed', 'false')
  button.addEventListener('click', () => {
    const shown = input.type === 'password'
    input.type = shown ? 'text' : 'password'
    button.setAttribute('aria-pressed', String(shown))
  })
  input.after(button)
  input.form.addEventListener('submit', () => {
    input.type = 'password'
    button.setAttribute('aria-pressed', 'false')
  })
}
"#;
