//! Replacing text across Pages: in an Area, a Subtree or the Pages a search
//! found, after listing every match.
//!
//! Text is matched as the find bar of a Page matches it (`web/src/lib/find.ts`):
//! only the text of a block is searched, block by block, and a match never
//! runs across a Page link, a Mention, a Status, an image, a line break or a
//! directive, nor from one block into the next. A replacement is plain text
//! that takes the formatting of the match's first character, and only the
//! characters that differ are changed, so a Comment's passage beside it keeps
//! its place. Each Page is changed as people's edits are, merged with what
//! they type (ADR-0001), as a Version of its own.

use super::tree::{beneath, path_to, readable_entry, root_of, Entry, Kind, PathEntry};
use super::versions::VersionSummary;
use super::{areas, permissions, Catalogue, Core, OpError, OpResult, Principal};
use crate::model::{Block, Inline, Marks};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "replace_in_pages",
        "Replaces text across Pages: every Page of an Area (area_id), a Page or Folder with everything beneath it (entry_id), or the Pages given (page_ids, such as those search found). Without `confirm` it changes nothing and lists the matches: each Page there with a match that the caller may read, its matches numbered from 1 with the text around them, whether the caller may change it, and a digest. To replace, call it again with the same input and `confirm` listing the Pages to change with their digests and the numbers of any matches to leave out. A Page where a match was added, removed or changed since they were listed is skipped, as is one the caller may only read. Only text is matched, block by block, never across a Page link, Mention, Status, image or line break; link targets are not searched. The replacement is plain text with the formatting of the match's first character. People editing a Page keep their work, and each Page changed gets one Version. At most 1000 matches are replaced at once. Needs the Write Role on each Page changed.",
        replace_in_pages,
    );
}

/// The most matches replaced at once, and listed one by one.
pub const MOST_REPLACEMENTS: u32 = 1000;

/// The most Pages that can be named by `page_ids`: as many as search returns.
const MOST_PAGES_NAMED: usize = 100;

/// How many characters of the text around a match are shown on either side.
const AROUND: usize = 40;

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Replacing {
    /// The text to look for. It cannot hold a line break.
    pub find: String,
    /// What takes its place, as plain text; empty to delete what is found. It
    /// cannot hold a line break.
    #[serde(default)]
    pub replace_with: String,
    /// Whether upper and lower case must match as given.
    #[serde(default)]
    pub match_case: bool,
    /// Whether only whole words match, not part of a longer word.
    #[serde(default)]
    pub whole_word: bool,
    /// Every Page of this Area. Give exactly one of area_id, entry_id and page_ids.
    #[serde(default)]
    pub area_id: Option<String>,
    /// This Page or Folder and everything beneath it.
    #[serde(default)]
    pub entry_id: Option<String>,
    /// These Pages, at most 100. Those that do not exist, are in the Trash or
    /// cannot be read are left out.
    #[serde(default)]
    pub page_ids: Option<Vec<String>>,
    /// Leave out to list the matches. To replace: the Pages from that listing
    /// to change, each with its digest. Pages of the listing not named here are
    /// left as they are.
    #[serde(default)]
    pub confirm: Option<Vec<Confirmed>>,
}

/// A Page of the listing to change.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct Confirmed {
    pub page_id: String,
    /// The digest the listing gave the Page.
    pub digest: String,
    /// The numbers of its matches to leave as they are, as the listing numbered them.
    #[serde(default)]
    pub leave_out: Vec<u32>,
}

/// The matches listed, or what replacing did.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Replaced {
    /// False when the matches were only listed and nothing changed.
    pub applied: bool,
    /// Each Page with a match that the caller may read, in the order of the
    /// tree or of the Pages given.
    pub pages: Vec<PageMatches>,
    /// How many matches these Pages hold together.
    pub count: u32,
    /// True when they hold more than are replaced at once: the Pages are then
    /// listed without their matches, and only some of them can be confirmed.
    pub too_many: bool,
}

/// A Page with matches.
#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PageMatches {
    pub page_id: String,
    pub title: String,
    pub area_id: String,
    /// The Folders and Pages above it, top first.
    pub path: Vec<PathEntry>,
    /// Whether the caller may change it. One they may only read is skipped.
    pub may_change: bool,
    /// Stands for its matches, what each says in order. Hand it back in `confirm`.
    pub digest: String,
    /// How many matches it holds.
    pub count: u32,
    /// Its matches in the order they stand, numbered from 1; empty when `too_many`.
    pub matches: Vec<Match>,
    /// What became of it; none when the matches were only listed.
    pub outcome: Option<ReplaceOutcome>,
    /// How many matches were replaced in it.
    pub replaced: u32,
    /// The Version that holds the change, when it was changed.
    pub version: Option<VersionSummary>,
}

/// One match, with the text around it in its block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Match {
    pub number: u32,
    /// The text before it, from the start of its block or ending in "…".
    pub before: String,
    /// What matched.
    pub text: String,
    /// The text after it, to the end of its block or ending in "…".
    pub after: String,
}

/// What became of a Page when replacing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReplaceOutcome {
    /// Its matches were replaced, but for those left out.
    Changed,
    /// It was not confirmed, or all its matches were left out.
    LeftOut,
    /// The caller may only read it.
    ReadOnly,
    /// Its matches changed since they were listed, so it was left as it is.
    ChangedSinceListed,
    /// Changing it failed; it is as it was.
    Failed,
}

/// What is looked for, as `Replacing` gives it.
struct Search {
    find: Vec<char>,
    match_case: bool,
    whole_word: bool,
}

pub fn replace_in_pages(core: &Core, principal: &Principal, input: Replacing) -> OpResult<Replaced> {
    areas::signed_in(principal)?;
    if input.find.is_empty() {
        return Err(OpError::InvalidInput("Enter the text to find.".into()));
    }
    if [&input.find, &input.replace_with].iter().any(|text| text.contains(['\n', '\r'])) {
        return Err(OpError::InvalidInput("Text to find or replace with cannot hold a line break.".into()));
    }
    let search = Search { find: input.find.chars().collect(), match_case: input.match_case, whole_word: input.whole_word };
    let scope = pages_in_scope(core, principal, &input)?;

    let confirmed: Option<HashMap<&str, &Confirmed>> =
        input.confirm.as_ref().map(|pages| pages.iter().map(|page| (page.page_id.as_str(), page)).collect());
    let mut pages: Vec<(PageMatches, Option<&Confirmed>)> = Vec::new();
    let mut count = 0u32;
    let mut replacing = 0u32;
    for InScope { page_id, title, area_id, may_change } in scope {
        let mut found = find(&core.live().content(&page_id)?, &search);
        let asked = confirmed.as_ref().and_then(|confirmed| confirmed.get(page_id.as_str())).copied();
        // A Page confirmed that holds no match any more changed since they were listed.
        if found.is_empty() && asked.is_none() {
            continue;
        }
        let digest = digest_of(&found);
        if let Some(asked) = asked.filter(|asked| may_change && asked.digest == digest) {
            replacing += found.iter().filter(|found| !asked.leave_out.contains(&found.number)).count() as u32;
            // Refused as soon as it is certain, so a large scope is not held in memory first.
            if replacing > MOST_REPLACEMENTS {
                return Err(OpError::InvalidInput(format!(
                    "That would replace at least {replacing} matches, and at most {MOST_REPLACEMENTS} are replaced at once. Leave some Pages out, or replace in fewer Pages."
                )));
            }
        }
        let page_count = found.len() as u32;
        let crossed = count <= MOST_REPLACEMENTS;
        count += page_count;
        // Past the limit the matches are not listed, so only those to replace are kept.
        if count > MOST_REPLACEMENTS {
            if crossed {
                for (page, asked) in &mut pages {
                    if asked.is_none() {
                        page.matches = Vec::new();
                    }
                }
            }
            if asked.is_none() {
                found = Vec::new();
            }
        }
        let path = path_to(&core.db(), principal, &page_id)?;
        pages.push((
            PageMatches {
                page_id,
                title,
                area_id,
                path,
                may_change,
                digest,
                count: page_count,
                matches: found,
                outcome: None,
                replaced: 0,
                version: None,
            },
            asked,
        ));
    }
    let too_many = count > MOST_REPLACEMENTS;

    if confirmed.is_some() {
        for (page, asked) in &mut pages {
            apply(core, principal, &search, &input.replace_with, page, *asked);
        }
    }

    let pages = pages
        .into_iter()
        .map(|(mut page, _)| {
            if too_many {
                page.matches.clear();
            }
            page
        })
        .collect();
    Ok(Replaced { applied: confirmed.is_some(), pages, count, too_many }.into())
}

/// Replaces in one Page as confirmed, and records what became of it.
fn apply(core: &Core, principal: &Principal, search: &Search, replacement: &str, page: &mut PageMatches, asked: Option<&Confirmed>) {
    let Some(asked) = asked else {
        page.outcome = Some(if page.may_change { ReplaceOutcome::LeftOut } else { ReplaceOutcome::ReadOnly });
        return;
    };
    if !page.may_change {
        page.outcome = Some(ReplaceOutcome::ReadOnly);
        return;
    }
    if asked.digest != page.digest {
        page.outcome = Some(ReplaceOutcome::ChangedSinceListed);
        return;
    }
    if page.matches.iter().all(|found| asked.leave_out.contains(&found.number)) {
        page.outcome = Some(ReplaceOutcome::LeftOut);
        return;
    }
    // Found again under the Page's lock, in what it holds by then.
    let mut stale = false;
    let mut replaced = 0;
    let changed = super::content::change_page(core, principal, &page.page_id, None, |blocks| {
        if digest_of(&find(&blocks, search)) != asked.digest {
            stale = true;
            return Ok(blocks);
        }
        let (blocks, count) = replace(blocks, search, replacement, &asked.leave_out);
        replaced = count;
        Ok(blocks)
    });
    page.outcome = Some(match changed {
        Ok(_) if stale => ReplaceOutcome::ChangedSinceListed,
        Ok(version) => {
            page.replaced = replaced;
            page.version = version;
            ReplaceOutcome::Changed
        }
        // The Write Role was taken away since the scope was read, or the Page is gone.
        Err(OpError::NotPermitted(_)) => ReplaceOutcome::ReadOnly,
        Err(OpError::NotFound(_)) => ReplaceOutcome::ChangedSinceListed,
        Err(error) => {
            eprintln!("replacing in Page {} failed: {error:?}", page.page_id);
            ReplaceOutcome::Failed
        }
    });
    if let Err(error) = core.let_go_of_page(&page.page_id) {
        eprintln!("letting go of Page {} after replacing in it failed: {error:#}", page.page_id);
    }
}

/// A Page to look through.
struct InScope {
    page_id: String,
    title: String,
    area_id: String,
    may_change: bool,
}

/// The Pages to look through: those the caller may read, outside the Trash.
fn pages_in_scope(core: &Core, principal: &Principal, input: &Replacing) -> Result<Vec<InScope>, OpError> {
    let db = core.db();
    let may_change = |role: permissions::Role| role >= permissions::Role::Write;
    match (&input.area_id, &input.entry_id, &input.page_ids) {
        (Some(area_id), None, None) => {
            let area = areas::readable_area(&db, principal, area_id)?;
            let entries = beneath(&db, principal, &area.id, &root_of(&db, &area.id)?)?;
            let mut pages = Vec::new();
            flatten(&entries, &area.id, &mut pages);
            Ok(pages)
        }
        (None, Some(entry_id), None) => {
            let entry = readable_entry(&db, principal, entry_id, None)?;
            let mut pages = Vec::new();
            if entry.kind == Kind::Page {
                pages.push(InScope { page_id: entry_id.clone(), title: entry.title, area_id: entry.area_id.clone(), may_change: may_change(entry.role) });
            }
            flatten(&beneath(&db, principal, &entry.area_id, entry_id)?, &entry.area_id, &mut pages);
            Ok(pages)
        }
        (None, None, Some(page_ids)) => {
            if page_ids.len() > MOST_PAGES_NAMED {
                return Err(OpError::InvalidInput(format!("Name at most {MOST_PAGES_NAMED} Pages.")));
            }
            let mut pages: Vec<InScope> = Vec::new();
            for page_id in page_ids {
                if pages.iter().any(|page| page.page_id == *page_id) {
                    continue;
                }
                match readable_entry(&db, principal, page_id, Some(Kind::Page)) {
                    Ok(entry) => pages.push(InScope { page_id: page_id.clone(), title: entry.title, area_id: entry.area_id, may_change: may_change(entry.role) }),
                    // Hidden is not found: one the caller may not read is left out like one that does not exist.
                    Err(OpError::NotFound(_)) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(pages)
        }
        _ => Err(OpError::InvalidInput("Say where to replace: give exactly one of an Area, a Page or Folder, or Pages.".into())),
    }
}

/// The Pages of a tree, top to bottom.
fn flatten(entries: &[Entry], area_id: &str, pages: &mut Vec<InScope>) {
    for entry in entries {
        if entry.kind == Kind::Page {
            pages.push(InScope {
                page_id: entry.id.clone(),
                title: entry.title.clone(),
                area_id: area_id.to_string(),
                may_change: entry.role >= permissions::Role::Write,
            });
        }
        flatten(&entry.children, area_id, pages);
    }
}

/// What stands for a Page's matches: what each says, in order. So a match
/// added, removed or changed since they were listed is noticed, and the numbers
/// of those left out still name the matches the caller saw, while typing
/// beside a match, as someone editing the Page at that moment may, is not.
fn digest_of(found: &[Match]) -> String {
    let mut hasher = Sha256::new();
    for found in found {
        hasher.update(found.text.as_bytes());
        hasher.update([0]);
    }
    hasher.finalize().iter().take(12).map(|byte| format!("{byte:02x}")).collect()
}

/// What can stand in a word, as the find bar has it: letters, marks, digits
/// and `_`. Marks are those of the blocks of combining characters.
fn in_word(character: char) -> bool {
    character.is_alphanumeric()
        || character == '_'
        || matches!(character, '\u{0300}'..='\u{036f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// A character as it is compared when case does not matter: its lower case,
/// where that is one character.
fn folded(character: char) -> char {
    let mut lower = character.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(one), None) => one,
        _ => character,
    }
}

/// Where in a run of text the search matches, as ranges of characters, from
/// the start on and never overlapping.
fn matches_in(run: &[char], search: &Search) -> Vec<std::ops::Range<usize>> {
    let length = search.find.len();
    let same = |a: char, b: char| if search.match_case { a == b } else { folded(a) == folded(b) };
    let mut found = Vec::new();
    let mut at = 0;
    while at + length <= run.len() {
        let here = run[at..at + length].iter().zip(&search.find).all(|(a, b)| same(*a, *b));
        let whole = !search.whole_word
            || (at.checked_sub(1).is_none_or(|before| !in_word(run[before])) && run.get(at + length).is_none_or(|after| !in_word(*after)));
        if here && whole {
            found.push(at..at + length);
            at += length;
        } else {
            at += 1;
        }
    }
    found
}

/// Every match in the content, in the order they stand.
fn find(blocks: &[Block], search: &Search) -> Vec<Match> {
    let mut found = Vec::new();
    let mut each_run = |run: &mut Run| {
        let text: Vec<char> = run.iter().map(|(character, _)| *character).collect();
        for range in matches_in(&text, search) {
            let before_start = range.start.saturating_sub(AROUND);
            let after_end = (range.end + AROUND).min(text.len());
            let before: String = text[before_start..range.start].iter().collect();
            let after: String = text[range.end..after_end].iter().collect();
            found.push(Match {
                number: found.len() as u32 + 1,
                before: if before_start > 0 { format!("…{before}") } else { before },
                text: text[range.clone()].iter().collect(),
                after: if after_end < text.len() { format!("{after}…") } else { after },
            });
        }
    };
    let mut blocks = blocks.to_vec();
    for block in &mut blocks {
        runs_of_block(block, &mut each_run);
    }
    found
}

/// The content with every match replaced but those whose numbers are left
/// out, and how many were replaced.
fn replace(mut blocks: Vec<Block>, search: &Search, replacement: &str, leave_out: &[u32]) -> (Vec<Block>, u32) {
    let replacement: Vec<char> = replacement.chars().collect();
    let mut number = 0;
    let mut replaced = 0;
    let mut each_run = |run: &mut Run| {
        let text: Vec<char> = run.iter().map(|(character, _)| *character).collect();
        // From the last to the first, so each range is still where it was found.
        let ranges = matches_in(&text, search);
        let first = number;
        number += ranges.len() as u32;
        for (index, range) in ranges.into_iter().enumerate().rev() {
            if leave_out.contains(&(first + index as u32 + 1)) {
                continue;
            }
            replaced += 1;
            replace_range(run, range, &replacement);
        }
    };
    for block in &mut blocks {
        runs_of_block(block, &mut each_run);
    }
    (blocks, replaced)
}

/// Puts the replacement in place of a range, changing only the characters
/// that differ, so what stands around them keeps its place. The new
/// characters take the formatting of the range's first character.
fn replace_range(run: &mut Run, range: std::ops::Range<usize>, replacement: &[char]) {
    let old = &run[range.clone()];
    let marks = old[0].1.clone();
    let same = old.iter().zip(replacement).take_while(|((a, _), b)| a == *b).count();
    let end = old[same..].iter().rev().zip(replacement[same..].iter().rev()).take_while(|((a, _), b)| a == *b).count();
    let added = replacement[same..replacement.len() - end].iter().map(|character| (*character, marks.clone()));
    run.splice(range.start + same..range.end - end, added);
}

/// A run of text side by side, character by character with its formatting.
type Run = Vec<(char, Marks)>;

/// Hands every run of text in a block to `each`, which may change it: the
/// text of each paragraph, heading, table cell and code block, broken
/// wherever something other than text stands.
fn runs_of_block(block: &mut Block, each: &mut dyn FnMut(&mut Run)) {
    match block {
        Block::Paragraph(content) | Block::Heading { content, .. } => runs_of_inlines(content, each),
        Block::CodeBlock { text, .. } => {
            let mut run: Run = text.chars().map(|character| (character, Marks::default())).collect();
            each(&mut run);
            *text = run.into_iter().map(|(character, _)| character).collect();
        }
        Block::Blockquote(children) | Block::Callout { content: children, .. } => {
            children.iter_mut().for_each(|child| runs_of_block(child, each));
        }
        Block::BulletList(items) | Block::OrderedList { items, .. } => {
            items.iter_mut().flatten().for_each(|child| runs_of_block(child, each));
        }
        Block::TaskList(items) => items.iter_mut().flat_map(|item| &mut item.content).for_each(|child| runs_of_block(child, each)),
        Block::Table(rows) => rows.iter_mut().flatten().for_each(|cell| runs_of_inlines(cell, each)),
        Block::HorizontalRule | Block::UnknownDirective { .. } => {}
    }
}

/// Hands each run of text side by side among inlines to `each`, and puts
/// what it makes of the run back in its place.
fn runs_of_inlines(content: &mut Vec<Inline>, each: &mut dyn FnMut(&mut Run)) {
    let mut result = Vec::with_capacity(content.len());
    let mut run: Run = Vec::new();
    let mut flush = |run: &mut Run, result: &mut Vec<Inline>| {
        if run.is_empty() {
            return;
        }
        each(run);
        // Back into pieces of text, one for each stretch in the same format.
        for (character, marks) in run.drain(..) {
            match result.last_mut() {
                Some(Inline::Text { text, marks: last }) if *last == marks => text.push(character),
                _ => result.push(Inline::Text { text: character.to_string(), marks }),
            }
        }
    };
    for inline in std::mem::take(content) {
        match inline {
            Inline::Text { text, marks } => run.extend(text.chars().map(|character| (character, marks.clone()))),
            other => {
                flush(&mut run, &mut result);
                result.push(other);
            }
        }
    }
    flush(&mut run, &mut result);
    *content = result;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, NewArea};
    use crate::ops::content::{get_page_markdown, replace_page, NewContent, OfPage};
    use crate::ops::permissions::Role;
    use crate::ops::testing::{fresh, give_role, member};
    use crate::ops::tree::{create_folder, create_page, NewEntry, NewPage};
    use crate::ops::versions::{list_versions, VersionsOfPage};

    fn area(core: &Core, admin: &Principal, name: &str) -> String {
        create_area(core, admin, NewArea { name: name.into() }).unwrap().output.id
    }

    fn page(core: &Core, writer: &Principal, area_id: &str, parent_id: Option<&str>, title: &str, markdown: &str) -> String {
        let entry = NewEntry { area_id: area_id.into(), parent_id: parent_id.map(Into::into), title: title.into() };
        let id = create_page(core, writer, NewPage { entry, markdown: None, template_id: None }).unwrap().output.id;
        if !markdown.is_empty() {
            replace_page(core, writer, NewContent { page_id: id.clone(), markdown: markdown.into() }).unwrap();
        }
        id
    }

    fn markdown(core: &Core, reader: &Principal, page_id: &str) -> String {
        get_page_markdown(core, reader, OfPage { page_id: page_id.into() }).unwrap().output.markdown
    }

    fn versions(core: &Core, reader: &Principal, page_id: &str) -> Vec<VersionSummary> {
        list_versions(core, reader, VersionsOfPage { page_id: page_id.into() }).unwrap().output.versions
    }

    fn in_area(area_id: &str, find: &str, replace_with: &str) -> Replacing {
        Replacing { find: find.into(), replace_with: replace_with.into(), area_id: Some(area_id.into()), ..Replacing::default() }
    }

    fn listed(core: &Core, by: &Principal, input: Replacing) -> Replaced {
        replace_in_pages(core, by, input).unwrap().output
    }

    /// Confirms every Page of a listing that may be changed, leaving nothing out.
    fn everything(listing: &Replaced) -> Vec<Confirmed> {
        listing
            .pages
            .iter()
            .filter(|page| page.may_change)
            .map(|page| Confirmed { page_id: page.page_id.clone(), digest: page.digest.clone(), leave_out: Vec::new() })
            .collect()
    }

    fn matched(page: &PageMatches) -> Vec<(&str, &str, &str)> {
        page.matches.iter().map(|found| (found.before.as_str(), found.text.as_str(), found.after.as_str())).collect()
    }

    #[test]
    fn listing_the_matches_names_every_page_and_match_and_changes_nothing() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &area_id, None, "Setup", "# Install Turtle\n\nRun turtle. Then run TURTLE again.");
        page(&core, &grace, &area_id, None, "Unrelated", "Nothing here.");
        let before = versions(&core, &grace, &setup).len();

        let found = listed(&core, &grace, in_area(&area_id, "turtle", "Tortoise"));

        assert!(!found.applied);
        assert_eq!(found.count, 3);
        assert_eq!(found.pages.len(), 1);
        let listed = &found.pages[0];
        assert_eq!((listed.title.as_str(), listed.may_change, listed.count, listed.outcome), ("Setup", true, 3, None));
        assert_eq!(matched(listed), [("Install ", "Turtle", ""), ("Run ", "turtle", ". Then run TURTLE again."), ("Run turtle. Then run ", "TURTLE", " again.")]);
        assert_eq!(listed.matches.iter().map(|found| found.number).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(markdown(&core, &grace, &setup), "# Install Turtle\n\nRun turtle. Then run TURTLE again.\n");
        assert_eq!(versions(&core, &grace, &setup).len(), before);
    }

    #[test]
    fn confirming_replaces_in_each_page_as_a_version_of_its_own_by_the_caller() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &area_id, None, "Setup", "Ask Bob. Bob knows.");
        let deploy = page(&core, &grace, &area_id, None, "Deploy", "Bob deploys.");
        let found = listed(&core, &grace, in_area(&area_id, "Bob", "Alice"));
        let (setup_before, deploy_before) = (versions(&core, &grace, &setup).len(), versions(&core, &grace, &deploy).len());

        let done = replace_in_pages(&core, &grace, Replacing { confirm: Some(everything(&found)), ..in_area(&area_id, "Bob", "Alice") })
            .unwrap()
            .output;

        assert!(done.applied);
        assert_eq!(markdown(&core, &grace, &setup), "Ask Alice. Alice knows.\n");
        assert_eq!(markdown(&core, &grace, &deploy), "Alice deploys.\n");
        let outcomes: Vec<(Option<ReplaceOutcome>, u32)> = done.pages.iter().map(|page| (page.outcome, page.replaced)).collect();
        assert_eq!(outcomes, [(Some(ReplaceOutcome::Changed), 2), (Some(ReplaceOutcome::Changed), 1)]);
        let setup_versions = versions(&core, &grace, &setup);
        assert_eq!(setup_versions.len(), setup_before + 1);
        assert_eq!(versions(&core, &grace, &deploy).len(), deploy_before + 1);
        assert_eq!(done.pages[0].version.as_ref(), setup_versions.first());
        assert!(matches!(&setup_versions[0].authors[..], [crate::ops::versions::Author::Member { name, .. }] if name == "Grace"));
    }

    #[test]
    fn matches_and_pages_left_out_stay_as_they_are() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &area_id, None, "Setup", "one, one, one");
        let deploy = page(&core, &grace, &area_id, None, "Deploy", "one");
        let found = listed(&core, &grace, in_area(&area_id, "one", "two"));
        let setup_page = found.pages.iter().find(|page| page.page_id == setup).unwrap();
        let confirm = vec![Confirmed { page_id: setup.clone(), digest: setup_page.digest.clone(), leave_out: vec![2] }];

        let done = replace_in_pages(&core, &grace, Replacing { confirm: Some(confirm), ..in_area(&area_id, "one", "two") }).unwrap().output;

        assert_eq!(markdown(&core, &grace, &setup), "two, one, two\n");
        assert_eq!(markdown(&core, &grace, &deploy), "one\n");
        let deploy_page = done.pages.iter().find(|page| page.page_id == deploy).unwrap();
        assert_eq!(deploy_page.outcome, Some(ReplaceOutcome::LeftOut));
    }

    #[test]
    fn a_page_the_caller_may_only_read_is_listed_and_skipped_and_one_they_cannot_read_or_in_the_trash_is_not_listed() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let written = area(&core, &grace, "Engineering");
        let read = area(&core, &grace, "Handbook");
        let hidden = area(&core, &grace, "Board");
        give_role(&core, &written, &ken, Role::Write);
        give_role(&core, &read, &ken, Role::Read);
        let changeable = page(&core, &grace, &written, None, "Setup", "Bob");
        let readable = page(&core, &grace, &read, None, "Rules", "Bob");
        let secret = page(&core, &grace, &hidden, None, "Salaries", "Bob");
        let trashed = page(&core, &grace, &written, None, "Old", "Bob");
        crate::ops::trash::move_to_trash(&core, &grace, crate::ops::trash::EntryId { id: trashed.clone() }).unwrap();
        let named = || Replacing {
            find: "Bob".into(),
            replace_with: "Alice".into(),
            page_ids: Some(vec![changeable.clone(), readable.clone(), secret.clone(), trashed.clone()]),
            ..Replacing::default()
        };

        let found = listed(&core, &ken, named());
        let listed: Vec<(&str, bool)> = found.pages.iter().map(|page| (page.page_id.as_str(), page.may_change)).collect();
        assert_eq!(listed, [(changeable.as_str(), true), (readable.as_str(), false)]);

        let mut confirm = everything(&found);
        confirm.push(Confirmed { page_id: readable.clone(), digest: found.pages[1].digest.clone(), leave_out: Vec::new() });
        let done = replace_in_pages(&core, &ken, Replacing { confirm: Some(confirm), ..named() }).unwrap().output;
        assert_eq!(done.pages.iter().map(|page| page.outcome).collect::<Vec<_>>(), [Some(ReplaceOutcome::Changed), Some(ReplaceOutcome::ReadOnly)]);
        assert_eq!(markdown(&core, &grace, &changeable), "Alice\n");
        assert_eq!(markdown(&core, &grace, &readable), "Bob\n");
        assert_eq!(markdown(&core, &grace, &secret), "Bob\n");
    }

    #[test]
    fn an_area_or_entry_the_caller_cannot_read_is_not_found() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let hidden = area(&core, &grace, "Board");
        let folder = create_folder(&core, &grace, NewEntry { area_id: hidden.clone(), parent_id: None, title: "Plans".into() }).unwrap().output.id;

        let in_area = replace_in_pages(&core, &ken, in_area(&hidden, "Bob", "Alice"));
        let in_entry = replace_in_pages(&core, &ken, Replacing { find: "Bob".into(), entry_id: Some(folder), ..Replacing::default() });

        assert!(matches!(in_area, Err(OpError::NotFound(_))));
        assert!(matches!(in_entry, Err(OpError::NotFound(_))));
    }

    #[test]
    fn an_entry_takes_in_its_subtree_and_nothing_beside_it() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let folder = create_folder(&core, &grace, NewEntry { area_id: area_id.clone(), parent_id: None, title: "Ops".into() }).unwrap().output.id;
        let inside = page(&core, &grace, &area_id, Some(&folder), "Deploy", "Bob");
        let deeper = page(&core, &grace, &area_id, Some(&inside), "Rollback", "Bob");
        page(&core, &grace, &area_id, None, "Elsewhere", "Bob");

        let found = listed(&core, &grace, Replacing { find: "Bob".into(), entry_id: Some(folder), ..Replacing::default() });

        assert_eq!(found.pages.iter().map(|page| page.page_id.clone()).collect::<Vec<_>>(), [inside.clone(), deeper]);
        assert_eq!(found.pages[1].path.iter().map(|step| step.title.as_str()).collect::<Vec<_>>(), ["Ops", "Deploy"]);
    }

    #[test]
    fn a_page_whose_matches_changed_since_they_were_listed_is_skipped() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &area_id, None, "Setup", "Ask Bob.\n\nUnrelated.");
        let deploy = page(&core, &grace, &area_id, None, "Deploy", "Ask Bob.\n\nUnrelated.");
        let found = listed(&core, &grace, in_area(&area_id, "Bob", "Alice"));
        // Someone adds a match to one, and only writes beside the match in the other.
        replace_page(&core, &grace, NewContent { page_id: setup.clone(), markdown: "Ask Bob, or Bob's team.\n\nUnrelated.".into() }).unwrap();
        replace_page(&core, &grace, NewContent { page_id: deploy.clone(), markdown: "Please ask Bob today.\n\nUnrelated.".into() }).unwrap();

        let done = replace_in_pages(&core, &grace, Replacing { confirm: Some(everything(&found)), ..in_area(&area_id, "Bob", "Alice") }).unwrap().output;

        assert_eq!(done.pages.iter().map(|page| page.outcome).collect::<Vec<_>>(), [Some(ReplaceOutcome::ChangedSinceListed), Some(ReplaceOutcome::Changed)]);
        assert_eq!(markdown(&core, &grace, &setup), "Ask Bob, or Bob's team.\n\nUnrelated.\n");
        assert_eq!(markdown(&core, &grace, &deploy), "Please ask Alice today.\n\nUnrelated.\n");
    }

    #[test]
    fn matching_follows_the_find_bar_case_whole_words_and_never_across_a_page_link() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let target = page(&core, &grace, &area_id, None, "Target", "");
        let text = format!("Cat, cat and concat. ca[Target](turtle:{target})t\n\n```\ncat file\n```\n\n| cat |\n| --- |\n| x |");
        let setup = page(&core, &grace, &area_id, None, "Setup", &text);
        let count = |match_case: bool, whole_word: bool| {
            let input = Replacing { find: "cat".into(), match_case, whole_word, entry_id: Some(setup.clone()), ..Replacing::default() };
            listed(&core, &grace, input).count
        };

        // Cat, cat, concat, the code block and the table header; never the "ca…t" around the link.
        assert_eq!(count(false, false), 5);
        assert_eq!(count(true, false), 4);
        assert_eq!(count(false, true), 4);
        assert_eq!(count(true, true), 3);
    }

    #[test]
    fn a_replacement_takes_the_format_of_the_first_character_and_keeps_the_rest() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &area_id, None, "Setup", "Use **Tur**tle and [Turtle](https://turtle.example) now.");
        let input = || Replacing { entry_id: Some(setup.clone()), find: "Turtle".into(), replace_with: "Turtles".into(), ..Replacing::default() };
        let found = listed(&core, &grace, input());

        replace_in_pages(&core, &grace, Replacing { confirm: Some(everything(&found)), ..input() }).unwrap();

        // The "s" added is bold, as the "T" the first match starts with; the link keeps its target.
        assert_eq!(markdown(&core, &grace, &setup), "Use **Tur**tle**s** and [Turtles](<https://turtle.example>) now.\n");
    }

    #[test]
    fn a_comment_passage_beside_a_match_keeps_its_text() {
        use base64::engine::general_purpose::STANDARD as BASE64;
        use base64::Engine;
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &area_id, None, "Setup", "Run the backups on Monday and on Monday night.");
        let comment = crate::ops::comments::NewComment {
            page_id: setup.clone(),
            text: "Which ones?".into(),
            quote: Some("backups on".into()),
            ..crate::ops::comments::NewComment::default()
        };
        let thread = crate::ops::comments::add_comment(&core, &grace, comment).unwrap().output;
        let input = || Replacing { entry_id: Some(setup.clone()), find: "Monday".into(), replace_with: "Tuesday".into(), ..Replacing::default() };
        let found = listed(&core, &grace, input());

        replace_in_pages(&core, &grace, Replacing { confirm: Some(everything(&found)), ..input() }).unwrap();

        assert_eq!(markdown(&core, &grace, &setup), "Run the backups on Tuesday and on Tuesday night.\n");
        let anchor = thread.passage.unwrap().anchor;
        let anchor = crate::passage::Anchor::decode(&BASE64.decode(anchor.start).unwrap(), &BASE64.decode(anchor.end).unwrap()).unwrap();
        let open = core.live().open(&setup).unwrap();
        assert_eq!(crate::passage::text(&open.doc, &anchor).as_deref(), Some("backups on"));
    }

    #[test]
    fn more_matches_than_are_replaced_at_once_are_counted_but_not_listed_nor_replaced() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let setup = page(&core, &grace, &area_id, None, "Setup", &"x ".repeat(MOST_REPLACEMENTS as usize + 1));
        let input = || Replacing { entry_id: Some(setup.clone()), find: "x".into(), replace_with: "y".into(), ..Replacing::default() };

        let found = listed(&core, &grace, input());
        assert!(found.too_many);
        assert_eq!(found.count, MOST_REPLACEMENTS + 1);
        assert!(found.pages[0].matches.is_empty());

        let refused = replace_in_pages(&core, &grace, Replacing { confirm: Some(everything(&found)), ..input() });
        assert!(matches!(refused, Err(OpError::InvalidInput(message)) if message.contains("1001")));
        let left_out = vec![Confirmed { page_id: setup.clone(), digest: found.pages[0].digest.clone(), leave_out: vec![1] }];
        let done = replace_in_pages(&core, &grace, Replacing { confirm: Some(left_out), ..input() }).unwrap().output;
        assert_eq!(done.pages[0].replaced, MOST_REPLACEMENTS);
        assert!(markdown(&core, &grace, &setup).starts_with("x y y"));
    }

    #[test]
    fn more_matches_than_are_replaced_at_once_across_pages_are_refused() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let half = "x ".repeat(MOST_REPLACEMENTS as usize / 2 + 1);
        let setup = page(&core, &grace, &area_id, None, "Setup", &half);
        let backups = page(&core, &grace, &area_id, None, "Backups", &half);
        let input = || in_area(&area_id, "x", "y");

        let found = listed(&core, &grace, input());
        assert!(found.too_many);
        assert!(found.pages.iter().all(|page| page.matches.is_empty() && page.count == MOST_REPLACEMENTS / 2 + 1));

        let refused = replace_in_pages(&core, &grace, Replacing { confirm: Some(everything(&found)), ..input() });
        assert!(matches!(refused, Err(OpError::InvalidInput(_))));
        assert_eq!(markdown(&core, &grace, &setup), markdown(&core, &grace, &backups));
        assert!(!markdown(&core, &grace, &setup).contains('y'));
    }

    #[test]
    fn a_line_break_an_empty_search_or_no_single_scope_is_refused() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area_id = area(&core, &grace, "Engineering");
        let refused = |input: Replacing| matches!(replace_in_pages(&core, &grace, input), Err(OpError::InvalidInput(_)));

        assert!(refused(in_area(&area_id, "a\nb", "c")));
        assert!(refused(in_area(&area_id, "a", "c\r\nd")));
        assert!(refused(in_area(&area_id, "", "c")));
        assert!(refused(Replacing { find: "a".into(), ..Replacing::default() }));
        assert!(refused(Replacing { entry_id: Some(area_id.clone()), ..in_area(&area_id, "a", "b") }));
    }
}
