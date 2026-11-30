//! The report on an import from a ZIP of Markdown files that lost something,
//! written as a Page beside what was imported: what did not come across,
//! the files left out, and a checklist of the Pages to look at.

use super::OnPage;
use crate::ops::import::Problem;
use crate::ops::tree::{Entry, Kind};

/// The most files left out the report lists; the answer holds them all.
const LISTED_LEFT_OUT: usize = 200;

/// The report Page's title.
pub fn title(date: &str) -> String {
    format!("Import report: Markdown files ({date})")
}

/// An imported Page with something to look at, and where it is.
pub struct Checked {
    /// The Page's key in the Bundle: the path of its file in the ZIP.
    pub key: String,
    pub page_id: String,
    /// The titles of the Pages and Folders above it, from the top down.
    pub path: Vec<String>,
    pub on_page: OnPage,
}

/// How many Pages, Folders and Attachments came across.
pub struct CameAcross {
    pages: usize,
    folders: usize,
    attachments: usize,
}

impl CameAcross {
    pub fn count(entries: &[Entry], attachments: usize) -> CameAcross {
        fn walk(entries: &[Entry], counted: &mut CameAcross) {
            for entry in entries {
                match entry.kind {
                    Kind::Page => counted.pages += 1,
                    Kind::Folder => counted.folders += 1,
                }
                walk(&entry.children, counted);
            }
        }
        let mut counted = CameAcross { pages: 0, folders: 0, attachments };
        walk(entries, &mut counted);
        counted
    }
}

/// The report Page's content, in Markdown.
pub fn markdown(came_across: &CameAcross, pages: &[Checked], not_across: &[Problem], left_out: &[String], date: &str) -> String {
    let mut out = format!(
        "This Page tells what did not come across when a ZIP of Markdown files was imported on {date}. To undo the import, choose **Imports** in the menu of this Area.\n\n"
    );
    let nowhere: usize = pages.iter().map(|page| page.on_page.nowhere.len()).sum();
    let html = pages.iter().filter(|page| page.on_page.html_kept).count();
    out += "## Summary\n\n";
    out += &format!(
        "- {}, {} and {} came across.\n- {} did not come across, {} left out, {} nowhere and {} HTML kept as text.\n\n",
        counted(came_across.pages, "Page", "Pages"),
        counted(came_across.folders, "Folder", "Folders"),
        counted(came_across.attachments, "Attachment", "Attachments"),
        counted(not_across.len(), "file", "files"),
        counted(left_out.len(), "file was", "files were"),
        counted(nowhere, "link leads", "links lead"),
        counted(html, "Page holds", "Pages hold"),
    );
    if !pages.is_empty() {
        out += "## Pages to check\n\n";
        out += "Each of these Pages holds something that did not come across as it should. Its content is as it was in the ZIP. Check a Page off once you have looked at it.\n\n";
        for page in pages {
            let place = if page.path.is_empty() { String::new() } else { format!(" (in {})", page.path.join(" › ")) };
            out += &format!("- [ ] [](turtle:{}){place}: {}\n", page.page_id, what_to_check(&page.on_page));
        }
        out += "\n";
    }
    if !not_across.is_empty() {
        out += "## Did not come across\n\n";
        for problem in not_across {
            out += &format!("- {}: {}\n", code(&problem.file), problem.message);
        }
        out += "\n";
    }
    if !left_out.is_empty() {
        out += "## Files left out\n\n";
        out += "Each of these files in the ZIP is not Markdown, no Page links to it and it is in no Page's `_attachments` directory.\n\n";
        for path in left_out.iter().take(LISTED_LEFT_OUT) {
            out += &format!("- {}\n", code(path));
        }
        if left_out.len() > LISTED_LEFT_OUT {
            out += &format!("\nAnd {} more {} left out.\n", left_out.len() - LISTED_LEFT_OUT, if left_out.len() - LISTED_LEFT_OUT == 1 { "file was" } else { "files were" });
        }
    }
    out
}

/// "1 Page", "3 Pages".
fn counted(count: usize, one: &str, more: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { more })
}

/// What to look at on a Page: "Leads nowhere: `a.md`, `b.png`. Holds HTML kept as text."
fn what_to_check(on_page: &OnPage) -> String {
    let mut parts = Vec::new();
    if !on_page.nowhere.is_empty() {
        let addresses: Vec<String> = on_page.nowhere.iter().map(|nowhere| code(&nowhere.address)).collect();
        parts.push(format!("Leads nowhere: {}.", addresses.join(", ")));
    }
    if on_page.html_kept {
        parts.push("Holds HTML kept as text.".to_string());
    }
    parts.join(" ")
}

/// Text as code, so a path or address reads as it is written: fenced with
/// more backticks than it holds in a row, and spaced from one at its ends.
fn code(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
    format!("{fence}{pad}{text}{pad}{fence}")
}
