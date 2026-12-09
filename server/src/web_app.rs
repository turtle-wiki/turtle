//! The web app, served from inside the binary so Turtle needs no files
//! beside it. `build.rs` embeds whatever `web/dist` holds at compile time.

use axum::extract::State;
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;

/// A file of the web app.
#[derive(Clone, Copy)]
pub struct File {
    /// Its address without the leading slash.
    pub name: &'static str,
    pub content: &'static [u8],
    /// What a browser checks its copy against, quotes included: the hash
    /// of the content, worked out by `build.rs` so no request hashes, and
    /// different as soon as a Release changes the file.
    pub etag: &'static str,
}

/// The web app as it was built when this binary was compiled.
pub const EMBEDDED: &[File] = include!(concat!(env!("OUT_DIR"), "/web_app_files.rs"));

/// Addresses below these never belong to a screen of the web app, so an
/// unknown one is an error instead of the app. OAuth's addresses are among
/// them, so a Turtle that does not offer OAuth says so to a client.
const NOT_SCREENS: &[&str] = &["api", "ws", "assets", ".well-known", "oauth"];

/// Answers every address no other route claims: a file of the web app with
/// that file, and any other address the app could show with the app itself,
/// so reloading a Page address works (ADR-0007).
pub fn router(files: &'static [File]) -> Router {
    Router::new().fallback(serve).with_state(files)
}

async fn serve(
    State(files): State<&'static [File]>,
    method: Method,
    uri: Uri,
    request: HeaderMap,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::NOT_FOUND.into_response();
    }
    let name = uri.path().trim_start_matches('/');
    if let Some(file) = find(files, name) {
        return file_response(file, &request);
    }
    let first = name.split('/').next().unwrap_or_default();
    if NOT_SCREENS.contains(&first) {
        return StatusCode::NOT_FOUND.into_response();
    }
    shell(files, &request)
}

/// The web app itself, as every address of a screen is answered, given the
/// headers of the request so a browser's copy that is still current is not
/// sent again.
pub fn shell(files: &'static [File], request: &HeaderMap) -> Response {
    match find(files, "index.html") {
        Some(app) => file_response(app, request),
        None => (
            StatusCode::NOT_FOUND,
            "This Turtle was built without the web app. Build web/ and then the server again.",
        )
            .into_response(),
    }
}

/// The web app's HTML, for content to be written into; None in a build
/// without the web app.
pub fn shell_html(files: &'static [File]) -> Option<String> {
    find(files, "index.html").map(|app| String::from_utf8_lossy(app.content).into_owned())
}

fn find(files: &'static [File], name: &str) -> Option<File> {
    files.iter().copied().find(|file| file.name == name)
}

fn file_response(file: File, request: &HeaderMap) -> Response {
    let content_type = [(header::CONTENT_TYPE, content_type(file.name))];
    // Vite puts a content hash into every name under assets/, so those can be
    // kept for good.
    if file.name.starts_with("assets/") {
        let cache = [(header::CACHE_CONTROL, "public, max-age=31536000, immutable")];
        return (content_type, cache, file.content).into_response();
    }
    // Everything else keeps its name from one Release to the next, so the
    // browser asks on each visit whether its copy is still current. The
    // entity tag lets the answer be a 304 without the file: appearance.js
    // and index.html stand before the first paint, and fetching them whole
    // every time would hold it up.
    let validation = [
        (header::CACHE_CONTROL, "no-cache"),
        (header::ETAG, file.etag),
    ];
    if still_current(request, file.etag) {
        return (StatusCode::NOT_MODIFIED, validation).into_response();
    }
    (content_type, validation, file.content).into_response()
}

/// Whether the browser's copy, by `If-None-Match`, is the one it would be
/// sent: any tag it lists, weak or strong, or `*` (RFC 9110, 13.1.2).
fn still_current(request: &HeaderMap, etag: &str) -> bool {
    request
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map_or("", |(_, extension)| extension) {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{header, Method, Request, StatusCode};
    use tower::ServiceExt;

    const APP_TAG: &str = "\"a1\"";
    const APPEARANCE_TAG: &str = "\"b2\"";

    const FILES: &[File] = &[
        File {
            name: "index.html",
            content: b"<!doctype html><title>Turtle</title>",
            etag: APP_TAG,
        },
        File {
            name: "appearance.js",
            content: b"document.documentElement.dataset.theme = 'dark'",
            etag: APPEARANCE_TAG,
        },
        File {
            name: "assets/app-3f9a.js",
            content: b"console.log('turtle')",
            etag: "\"c3\"",
        },
        File {
            name: "favicon.svg",
            content: b"<svg/>",
            etag: "\"d4\"",
        },
    ];

    struct Answer {
        status: StatusCode,
        content_type: Option<String>,
        cache_control: Option<String>,
        etag: Option<String>,
        body: String,
    }

    async fn request(files: &'static [File], method: Method, address: &str) -> Answer {
        request_with(files, method, address, &[]).await
    }

    async fn request_with(
        files: &'static [File],
        method: Method,
        address: &str,
        headers: &[(&str, &str)],
    ) -> Answer {
        let mut request = Request::builder().method(method).uri(address);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Body::empty()).unwrap();
        let response = router(files).oneshot(request).await.unwrap();
        let header = |name| {
            response
                .headers()
                .get(name)
                .map(|value: &axum::http::HeaderValue| value.to_str().unwrap().to_string())
        };
        Answer {
            status: response.status(),
            content_type: header(header::CONTENT_TYPE),
            cache_control: header(header::CACHE_CONTROL),
            etag: header(header::ETAG),
            body: String::from_utf8(
                axum::body::to_bytes(response.into_body(), usize::MAX)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap(),
        }
    }

    async fn get(address: &str) -> Answer {
        request(FILES, Method::GET, address).await
    }

    /// A browser checking whether its copy, with this tag, is still current.
    async fn revalidate(address: &str, if_none_match: &str) -> Answer {
        request_with(
            FILES,
            Method::GET,
            address,
            &[("If-None-Match", if_none_match)],
        )
        .await
    }

    #[tokio::test]
    async fn the_start_address_is_answered_with_the_app() {
        let answer = get("/").await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            answer.content_type.as_deref(),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(answer.body, "<!doctype html><title>Turtle</title>");
    }

    #[tokio::test]
    async fn a_file_of_the_app_is_served_with_its_type() {
        let script = get("/assets/app-3f9a.js").await;
        assert_eq!(script.status, StatusCode::OK);
        assert_eq!(
            script.content_type.as_deref(),
            Some("text/javascript; charset=utf-8")
        );
        assert_eq!(script.body, "console.log('turtle')");

        let icon = get("/favicon.svg").await;
        assert_eq!(icon.content_type.as_deref(), Some("image/svg+xml"));
    }

    #[tokio::test]
    async fn reloading_a_page_address_is_answered_with_the_app() {
        for address in [
            "/p/8f2c/release-notes",
            "/p/8f2c",
            "/sign-in",
            "/setup?next=%2F",
        ] {
            let answer = get(address).await;
            assert_eq!(answer.status, StatusCode::OK, "{address}");
            assert_eq!(
                answer.body, "<!doctype html><title>Turtle</title>",
                "{address}"
            );
        }
    }

    #[tokio::test]
    async fn unknown_addresses_outside_the_app_are_not_found() {
        for address in [
            "/api",
            "/api/pages/1/unknown",
            "/ws",
            "/ws/a/b",
            "/assets/gone-11aa.js",
        ] {
            let answer = get(address).await;
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{address}");
            assert_ne!(
                answer.body, "<!doctype html><title>Turtle</title>",
                "{address}"
            );
        }
    }

    #[tokio::test]
    async fn only_reading_is_answered_with_the_app() {
        let answer = request(FILES, Method::POST, "/p/8f2c").await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_app_is_checked_for_changes_while_its_hashed_files_are_kept() {
        assert_eq!(
            get("/p/8f2c").await.cache_control.as_deref(),
            Some("no-cache")
        );
        assert_eq!(
            get("/assets/app-3f9a.js").await.cache_control.as_deref(),
            Some("public, max-age=31536000, immutable")
        );
    }

    #[tokio::test]
    async fn what_is_checked_for_changes_carries_its_tag() {
        let script = get("/appearance.js").await;
        assert_eq!(script.etag.as_deref(), Some(APPEARANCE_TAG));
        assert_eq!(script.cache_control.as_deref(), Some("no-cache"));
        for address in ["/", "/index.html", "/p/8f2c/release-notes"] {
            assert_eq!(
                get(address).await.etag.as_deref(),
                Some(APP_TAG),
                "{address}"
            );
        }
    }

    #[tokio::test]
    async fn a_copy_that_is_still_current_is_not_sent_again() {
        for (address, tag) in [
            ("/appearance.js", APPEARANCE_TAG),
            ("/", APP_TAG),
            ("/p/8f2c/release-notes", APP_TAG),
        ] {
            let answer = revalidate(address, tag).await;
            assert_eq!(answer.status, StatusCode::NOT_MODIFIED, "{address}");
            assert_eq!(answer.body, "", "{address}");
            assert_eq!(answer.etag.as_deref(), Some(tag), "{address}");
            // Checked again on the next visit too.
            assert_eq!(
                answer.cache_control.as_deref(),
                Some("no-cache"),
                "{address}"
            );
        }
        let head = request_with(
            FILES,
            Method::HEAD,
            "/appearance.js",
            &[("If-None-Match", APPEARANCE_TAG)],
        )
        .await;
        assert_eq!(head.status, StatusCode::NOT_MODIFIED);
    }

    #[tokio::test]
    async fn a_copy_is_still_current_by_any_tag_the_browser_lists() {
        for if_none_match in ["\"a1\", \"b2\"", "\"old\",\"b2\"", "W/\"b2\"", "*"] {
            let answer = revalidate("/appearance.js", if_none_match).await;
            assert_eq!(answer.status, StatusCode::NOT_MODIFIED, "{if_none_match}");
        }
    }

    #[tokio::test]
    async fn a_copy_from_another_release_is_replaced() {
        for if_none_match in ["\"a1\"", "\"b2-old\"", "b2", ""] {
            let answer = revalidate("/appearance.js", if_none_match).await;
            assert_eq!(answer.status, StatusCode::OK, "{if_none_match}");
            assert_eq!(
                answer.body, "document.documentElement.dataset.theme = 'dark'",
                "{if_none_match}"
            );
            assert_eq!(
                answer.etag.as_deref(),
                Some(APPEARANCE_TAG),
                "{if_none_match}"
            );
        }
    }

    #[tokio::test]
    async fn a_build_without_the_web_app_says_so() {
        let answer = request(&[], Method::GET, "/").await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
        assert!(
            answer.body.contains("built without the web app"),
            "{}",
            answer.body
        );
    }
}
