//! A passage of a Page's content that a Thread is about.
//!
//! A passage is not content (ADR-0006): nothing is written into the Page.
//! It is two positions in the Page's collaborative document that move with
//! the text around them, as the editor's cursors do: its start sticks to its
//! first character and its end to its last, so text typed before it, inside
//! it and after it leaves it on what it was. Once all of its text is
//! deleted, the two meet and the passage is no longer in the Page.
//!
//! The positions are Yjs relative positions, encoded as Yjs encodes them, so
//! the editor makes and reads the same ones.
//!
//! Positions do not survive everything. A text of the document cannot move
//! from one block into another: when a paragraph is split or joined, the
//! editor's binding deletes the text that changes its block and writes it
//! anew, and the positions in it are lost though the words are there. So
//! while a Page is open, its passages are followed (`Followed`): after every
//! change each is looked for, and what was seen of it before the change,
//! what stood right before and after it and whether its text stood once,
//! tells where it went, or that it was deleted.

use crate::model::Inline;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Range;
use yrs::branch::BranchPtr;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Any, Assoc, Doc, IndexedSequence, OffsetKind, Out, ReadTxn, StickyIndex, Text, Transact, Xml, XmlElementRef,
    XmlFragment, XmlOut, XmlTextRef,
};

/// Where a passage is: its start and its end.
#[derive(Debug, Clone)]
pub struct Anchor {
    start: StickyIndex,
    end: StickyIndex,
}

impl Anchor {
    /// The anchor from its two positions as stored or as the editor sends
    /// them; none when either is not a position.
    pub fn decode(start: &[u8], end: &[u8]) -> Option<Anchor> {
        Some(Anchor { start: StickyIndex::decode_v1(start).ok()?, end: StickyIndex::decode_v1(end).ok()? })
    }

    /// Its two positions as stored and as the editor reads them.
    pub fn encode(&self) -> (Vec<u8>, Vec<u8>) {
        (self.start.encode_v1(), self.end.encode_v1())
    }
}

/// A Page's collaborative document read once, to place and find passages in.
/// It holds a reading transaction: changes to the document wait until it is
/// dropped.
pub struct Reading<'d> {
    txn: yrs::Transaction<'d>,
    flat: Flat,
    /// The Page as `find` matches a quote against it, made when first asked for.
    collapsed: OnceCell<(Vec<char>, Vec<usize>)>,
}

impl<'d> Reading<'d> {
    pub fn of(doc: &'d Doc) -> Reading<'d> {
        let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
        let txn = doc.transact();
        let flat = Flat::of(&txn, doc, &fragment);
        Reading { txn, flat, collapsed: OnceCell::new() }
    }

    /// The text the passage holds now, each block ending a line and each
    /// element in running text, such as a Mention, left out; none once none
    /// of its text is in the Page.
    pub fn text(&self, anchor: &Anchor) -> Option<String> {
        let start = self.flat.position(&self.txn, &anchor.start)?;
        let end = self.flat.position(&self.txn, &anchor.end)?;
        if start >= end {
            return None;
        }
        let text: String = self.flat.chars[start..end].iter().filter(|&&c| c != ELEMENT).collect();
        let text = text.trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    /// Whether the passage holds exactly the text it quoted, read as `find`
    /// reads a quote.
    pub fn says(&self, anchor: &Anchor, quote: &str) -> bool {
        self.text(anchor).is_some_and(|text| same(&text, quote))
    }

    /// Where the passage that quoted `quote` is now, for someone who has not
    /// followed it: at its positions while they hold the quoted text; else
    /// where the quote stands once in the Page, read as `find` reads it, if
    /// its positions are lost or the quote stands again from where it starts,
    /// as after a split; else at its positions while any of its text is left.
    /// `Followed` places a passage so when it first takes it in.
    #[cfg(test)]
    pub fn place(&self, anchor: &Anchor, quote: &str) -> Placed {
        self.place_seen(anchor, quote, None)
    }

    /// Where the passage is now, given what was seen of it before the Page
    /// last changed. Its positions decide while they hold any of its text.
    /// Once both are lost, what was seen tells its place apart from others
    /// that say the same, and a move from a deletion: the quote stood once
    /// and stands once, or stands at exactly one place between what stood
    /// right before and after the passage. Where neither singles a place
    /// out, the passage is in the Page no more: a Thread about the wrong
    /// place is worse than one that says its passage is gone.
    fn place_seen(&self, anchor: &Anchor, quote: &str, seen: Option<&Seen>) -> Placed {
        let now = self.text(anchor);
        if now.as_deref().is_some_and(|text| same(text, quote)) {
            return Placed::Kept;
        }
        let mut found = self.find(quote);
        if now.is_some() {
            // Text left at its positions is the passage, edited inside,
            // unless the quote stands again from where it starts or up to
            // where it ends, as after a split through it: one end is lost
            // and the other still marks the place.
            let (start, end) = (self.flat.position(&self.txn, &anchor.start), self.flat.position(&self.txn, &anchor.end));
            let again = match seen {
                Some(_) => found.iter().position(|occurrence| Some(occurrence.from) == start || Some(occurrence.to) == end),
                None => (found.len() == 1 && Some(found[0].from) == start).then_some(0),
            };
            return again.map_or(Placed::Kept, |again| Placed::Moved(found.swap_remove(again).anchor));
        }
        let at = match seen {
            Some(seen) if !(seen.stood_once && found.len() == 1) => {
                let mut between = found.iter().enumerate().filter(|(_, o)| self.surroundings(o.from, o.to) == seen.surroundings);
                match (between.next(), between.next()) {
                    (Some((at, _)), None) => Some(at),
                    _ => None,
                }
            }
            _ => (found.len() == 1).then_some(0),
        };
        at.map_or(Placed::Gone, |at| Placed::Moved(found.swap_remove(at).anchor))
    }

    /// What there is to see of a passage that is in the Page, for
    /// `place_seen` after the next change.
    fn seen(&self, anchor: &Anchor, quote: &str) -> Option<Seen> {
        let start = self.flat.position(&self.txn, &anchor.start)?;
        let end = self.flat.position(&self.txn, &anchor.end)?;
        (start < end).then(|| Seen { surroundings: self.surroundings(start, end), stood_once: self.find(quote).len() == 1 })
    }

    /// What stands right before and after the text between two places.
    fn surroundings(&self, start: usize, end: usize) -> Surroundings {
        let counts = |c: &&char| !c.is_whitespace() && **c != ELEMENT;
        let mut before: Vec<char> = self.flat.chars[..start].iter().rev().filter(counts).take(SURROUNDINGS_LENGTH).copied().collect();
        before.reverse();
        let after = self.flat.chars[end..].iter().filter(counts).take(SURROUNDINGS_LENGTH).copied().collect();
        Surroundings { before, after }
    }

    /// The Page's blocks at its top.
    pub fn top_blocks(&self) -> &[TopBlock] {
        &self.flat.top_blocks
    }

    /// Each place where `quote` occurs, read as the text says it: without
    /// formatting and without elements in running text, such as a Mention,
    /// each run of spaces and line breaks, also between blocks, as one space.
    pub fn find(&self, quote: &str) -> Vec<Occurrence> {
        let (wanted, _) = collapsed(&quote.chars().collect::<Vec<_>>());
        let wanted: Vec<char> = trim(&wanted).to_vec();
        let mut found = Vec::new();
        if wanted.is_empty() {
            return found;
        }
        let (text, at) = self.collapsed.get_or_init(|| collapsed(&self.flat.chars));
        let mut from = 0;
        while from + wanted.len() <= text.len() {
            if text[from..from + wanted.len()] == wanted[..] {
                let (first, last) = (at[from], at[from + wanted.len() - 1]);
                if let (Some(start), Some(end)) =
                    (self.flat.sticky(&self.txn, first, Assoc::After), self.flat.sticky(&self.txn, last + 1, Assoc::Before))
                {
                    let top_block = self.flat.top_ranges.iter().position(|range| range.contains(&first)).unwrap_or(0);
                    found.push(Occurrence { top_block, anchor: Anchor { start, end }, from: first, to: last + 1 });
                }
            }
            // Occurrences may overlap, and each counts.
            from += 1;
        }
        found
    }
}

/// Whether a text says the quote, each read as `find` reads a quote.
fn same(text: &str, quote: &str) -> bool {
    let (text, _) = collapsed(&text.chars().collect::<Vec<_>>());
    let (quote, _) = collapsed(&quote.chars().collect::<Vec<_>>());
    trim(&text) == trim(&quote)
}

/// Where a Thread's passage is now.
pub enum Placed {
    /// At its positions, which hold the text it quoted, or what is left of it
    /// after edits inside it.
    Kept,
    /// Where the text it quoted stands, once in the Page, while its positions
    /// no longer hold that text: the editor re-creates the text that moves
    /// when a paragraph is split or joined, and positions in it are lost.
    Moved(Anchor),
    /// In the Page no more.
    Gone,
}

/// A block at the top of the Page: a heading with its level and content, or
/// any other block.
#[derive(Clone)]
pub enum TopBlock {
    Heading { level: u8, content: Vec<Inline> },
    Other,
}

/// Where a quote occurs in the Page.
pub struct Occurrence {
    /// The block at the top of the Page it starts in, counting from 0.
    pub top_block: usize,
    pub anchor: Anchor,
    /// Where it starts and ends in the Page read as one line.
    from: usize,
    to: usize,
}

/// How much of what stands before and after a passage is remembered. Enough
/// to tell two places in running text apart; short, so that few changes
/// near a passage touch it.
const SURROUNDINGS_LENGTH: usize = 32;

/// What stands right before and after a passage, as far as
/// `SURROUNDINGS_LENGTH` and the Page's ends allow: its characters without
/// spaces, line breaks and elements in running text, so that splitting or
/// joining blocks changes none of it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Surroundings {
    before: Vec<char>,
    after: Vec<char>,
}

/// What was seen of a passage when it was last in the Page.
#[derive(Debug, Clone)]
struct Seen {
    surroundings: Surroundings,
    /// Whether its quote stood nowhere else in the Page. Then a place where
    /// it stands alone afterwards is the passage, wherever that is.
    stood_once: bool,
}

/// A Thread's passage as stored: the Thread, its quote and its two positions.
pub type Stored = (String, String, Vec<u8>, Vec<u8>);

/// The passages of a Page's Threads, followed while the Page is open in
/// memory: looked for after every change to the Page, with what was seen of
/// each before it.
#[derive(Default)]
pub struct Followed {
    passages: Vec<FollowedPassage>,
}

/// A Thread's passage as it is followed.
pub struct FollowedPassage {
    pub thread_id: String,
    quote: String,
    pub anchor: Anchor,
    /// Whether any of its text was in the Page at the last look.
    pub in_page: bool,
    seen: Option<Seen>,
    /// Found at new positions that are not stored yet.
    unsaved: bool,
}

impl Followed {
    /// Takes in the passages as stored and looks for each: one followed
    /// already stays as it is followed, since its stored positions may be
    /// older, and one whose Thread is no longer stored is dropped. Says
    /// whether one was found at new positions.
    pub fn take_in(&mut self, stored: Vec<Stored>, doc: &Doc) -> bool {
        let mut followed: HashMap<String, FollowedPassage> =
            std::mem::take(&mut self.passages).into_iter().map(|passage| (passage.thread_id.clone(), passage)).collect();
        for (thread_id, quote, start, end) in stored {
            let passage = followed.remove(&thread_id).or_else(|| {
                let anchor = Anchor::decode(&start, &end)?;
                Some(FollowedPassage { thread_id, quote, anchor, in_page: false, seen: None, unsaved: false })
            });
            self.passages.extend(passage);
        }
        self.look(doc)
    }

    /// Looks for each passage in the Page as it is now. Says whether one was
    /// found at new positions.
    pub fn look(&mut self, doc: &Doc) -> bool {
        if self.passages.is_empty() {
            return false;
        }
        let reading = Reading::of(doc);
        let mut moved = false;
        for passage in &mut self.passages {
            passage.in_page = match reading.place_seen(&passage.anchor, &passage.quote, passage.seen.as_ref()) {
                Placed::Kept => true,
                Placed::Moved(anchor) => {
                    passage.anchor = anchor;
                    passage.unsaved = true;
                    moved = true;
                    true
                }
                Placed::Gone => false,
            };
            // A passage that is gone keeps what was seen of it, to be found
            // by should its text come back, as when its deletion is undone.
            if passage.in_page {
                passage.seen = reading.seen(&passage.anchor, &passage.quote);
            }
        }
        moved
    }

    pub fn passages(&self) -> &[FollowedPassage] {
        &self.passages
    }

    /// The passages found at positions that are not stored yet: the Thread
    /// and its two positions.
    pub fn unsaved(&self) -> Vec<(String, Vec<u8>, Vec<u8>)> {
        let unsaved = self.passages.iter().filter(|passage| passage.unsaved);
        unsaved.map(|passage| (passage.thread_id.clone(), passage.anchor.encode().0, passage.anchor.encode().1)).collect()
    }

    /// Notes that these positions of a Thread's passage are stored.
    /// Found again at other positions meanwhile, it stays unsaved.
    pub fn saved(&mut self, thread_id: &str, start: &[u8], end: &[u8]) {
        for passage in &mut self.passages {
            if passage.thread_id == thread_id && passage.anchor.encode() == (start.to_vec(), end.to_vec()) {
                passage.unsaved = false;
            }
        }
    }
}

/// The fragment the editor binds to.
const FRAGMENT: &str = "default";

/// Stands for an element in running text, such as a Mention, which no quote matches.
const ELEMENT: char = '\u{fffc}';

/// The elements that sit in running text rather than holding it.
const INLINE_ELEMENTS: &[&str] = &["hardBreak", "image", "pageLink", "mention", "unknownDirective", "status"];

/// The whole Page as one line of characters, with where each text and each
/// element's children are in it.
struct Flat {
    chars: Vec<char>,
    /// Each text by its branch: where it starts and its characters.
    texts: HashMap<BranchPtr, (usize, XmlTextRef, Vec<char>)>,
    /// Each element holding blocks or running text by its branch: where each
    /// of its children starts, and where it ends.
    elements: HashMap<BranchPtr, Vec<usize>>,
    top_blocks: Vec<TopBlock>,
    top_ranges: Vec<Range<usize>>,
    /// The unit the document counts positions in texts in.
    kind: OffsetKind,
}

impl Flat {
    fn of<T: ReadTxn>(txn: &T, doc: &Doc, fragment: &yrs::XmlFragmentRef) -> Flat {
        let mut flat = Flat {
            chars: Vec::new(),
            texts: HashMap::new(),
            elements: HashMap::new(),
            top_blocks: Vec::new(),
            top_ranges: Vec::new(),
            kind: doc.offset_kind(),
        };
        let mut starts = Vec::new();
        for child in fragment.children(txn) {
            let start = flat.chars.len();
            starts.push(start);
            flat.top_blocks.push(match &child {
                XmlOut::Element(element) if element.tag().as_ref() == "heading" => TopBlock::Heading {
                    level: heading_level(txn, element),
                    content: crate::ydoc::inlines_of(txn, element),
                },
                _ => TopBlock::Other,
            });
            flat.add(txn, child);
            flat.top_ranges.push(start..flat.chars.len());
        }
        starts.push(flat.chars.len());
        flat.elements.insert(BranchPtr::from(AsRef::<yrs::branch::Branch>::as_ref(fragment)), starts);
        flat
    }

    fn add<T: ReadTxn>(&mut self, txn: &T, node: XmlOut) {
        match node {
            XmlOut::Text(text) => {
                let chars: Vec<char> = text
                    .diff(txn, yrs::types::text::YChange::identity)
                    .into_iter()
                    .filter_map(|chunk| match chunk.insert {
                        Out::Any(Any::String(s)) => Some(s.to_string()),
                        _ => None,
                    })
                    .collect::<String>()
                    .chars()
                    .collect();
                let key = BranchPtr::from(AsRef::<yrs::branch::Branch>::as_ref(&text));
                self.texts.insert(key, (self.chars.len(), text, chars.clone()));
                self.chars.extend(chars);
            }
            XmlOut::Element(element) if INLINE_ELEMENTS.contains(&element.tag().as_ref()) => {
                self.chars.push(if element.tag().as_ref() == "hardBreak" { '\n' } else { ELEMENT });
            }
            XmlOut::Element(element) => {
                let mut starts = Vec::new();
                for child in element.children(txn) {
                    starts.push(self.chars.len());
                    self.add(txn, child);
                }
                starts.push(self.chars.len());
                self.elements.insert(BranchPtr::from(AsRef::<yrs::branch::Branch>::as_ref(&element)), starts);
                // A block ends a line, so a quote never runs two blocks together.
                self.chars.push('\n');
            }
            XmlOut::Fragment(fragment) => {
                for child in fragment.children(txn) {
                    self.add(txn, child);
                }
            }
        }
    }

    /// Where in the line a position is now; none when it is in no part of
    /// the Page any more.
    fn position<T: ReadTxn>(&self, txn: &T, index: &StickyIndex) -> Option<usize> {
        let offset = index.get_offset(txn)?;
        if let Some((start, _, chars)) = self.texts.get(&offset.branch) {
            return Some(start + chars_in(self.kind, chars, offset.index));
        }
        let starts = self.elements.get(&offset.branch)?;
        starts.get(offset.index as usize).or(starts.last()).copied()
    }

    /// A position at the given place in the line, which is in a text:
    /// sticking to the character there (`After`) or to the one before it
    /// (`Before`).
    fn sticky<T: ReadTxn>(&self, txn: &T, at: usize, assoc: Assoc) -> Option<StickyIndex> {
        let character = if assoc == Assoc::After { at } else { at.checked_sub(1)? };
        let (start, text, chars) = self.texts.values().find(|(start, _, chars)| (*start..start + chars.len()).contains(&character))?;
        let kind = self.kind;
        let index: u32 = chars[..at - start]
            .iter()
            .map(|c| match kind {
                OffsetKind::Bytes => c.len_utf8() as u32,
                OffsetKind::Utf16 => c.len_utf16() as u32,
            })
            .sum();
        text.sticky_index(txn, index, assoc)
    }
}

/// How many characters of a text an index into it, counted in the document's unit, covers.
fn chars_in(kind: OffsetKind, chars: &[char], index: u32) -> usize {
    let mut counted = 0;
    for (position, c) in chars.iter().enumerate() {
        if counted >= index {
            return position;
        }
        counted += match kind {
            OffsetKind::Bytes => c.len_utf8() as u32,
            OffsetKind::Utf16 => c.len_utf16() as u32,
        };
    }
    chars.len()
}

/// The characters with each run of whitespace as one space, and where each
/// of them came from.
fn collapsed(chars: &[char]) -> (Vec<char>, Vec<usize>) {
    let mut text = Vec::new();
    let mut at = Vec::new();
    for (position, &c) in chars.iter().enumerate() {
        // An element in running text, such as a Mention, is in no quote.
        if c == ELEMENT {
            continue;
        }
        if c.is_whitespace() {
            if text.last() != Some(&' ') {
                text.push(' ');
                at.push(position);
            }
        } else {
            text.push(c);
            at.push(position);
        }
    }
    (text, at)
}

fn trim(chars: &[char]) -> &[char] {
    let start = chars.iter().position(|c| *c != ' ').unwrap_or(chars.len());
    let end = chars.iter().rposition(|c| *c != ' ').map_or(start, |end| end + 1);
    &chars[start..end]
}

fn heading_level<T: ReadTxn>(txn: &T, element: &XmlElementRef) -> u8 {
    match element.get_attribute(txn, "level") {
        Some(Out::Any(Any::Number(yrs::Number::Int(level)))) => level.clamp(1, 6) as u8,
        Some(Out::Any(Any::Number(yrs::Number::Float(level)))) => level.clamp(1.0, 6.0) as u8,
        Some(Out::Any(Any::String(level))) => level.parse().unwrap_or(1),
        _ => 1,
    }
}

/// The text a passage holds now, as `Reading::text` gives it.
#[cfg(test)]
pub fn text(doc: &Doc, anchor: &Anchor) -> Option<String> {
    Reading::of(doc).text(anchor)
}

/// The Page's blocks at its top and where a quote occurs, as `Reading::find` gives them.
#[cfg(test)]
pub fn find(doc: &Doc, quote: &str) -> (Vec<TopBlock>, Vec<Occurrence>) {
    let reading = Reading::of(doc);
    (reading.top_blocks().to_vec(), reading.find(quote))
}

/// Where a passage is now, as `Reading::place` gives it.
#[cfg(test)]
pub fn place(doc: &Doc, anchor: &Anchor, quote: &str) -> Placed {
    Reading::of(doc).place(anchor, quote)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::from_markdown;
    use yrs::updates::decoder::Decode;
    use yrs::{GetString, Update};

    /// A document holding the Markdown, as the editor would.
    fn page(markdown: &str) -> Doc {
        let doc = Doc::new();
        crate::ydoc::write(&doc, &from_markdown(markdown));
        doc
    }

    fn only(doc: &Doc, quote: &str) -> Anchor {
        let (_, found) = find(doc, quote);
        assert_eq!(found.len(), 1, "{quote} is not there once");
        found.into_iter().next().unwrap().anchor
    }

    /// Another person's copy of the document, synced with it.
    fn copy(doc: &Doc) -> Doc {
        let other = Doc::new();
        let state = doc.transact().encode_state_as_update_v1(&Default::default());
        other.transact_mut().apply_update(Update::decode_v1(&state).unwrap()).unwrap();
        other
    }

    /// Brings what changed in `from` into `to`, as the editing connection does.
    fn sync(from: &Doc, to: &Doc) {
        let update = from.transact().encode_state_as_update_v1(&to.transact().state_vector());
        to.transact_mut().apply_update(Update::decode_v1(&update).unwrap()).unwrap();
    }

    /// The first text of the block at the top with this index.
    fn text_of_block(doc: &Doc, block: u32) -> XmlTextRef {
        let fragment = doc.get_or_insert_xml_fragment("default");
        let txn = doc.transact();
        let Some(XmlOut::Element(element)) = fragment.get(&txn, block) else { panic!("no block {block}") };
        let Some(XmlOut::Text(text)) = element.get(&txn, 0) else { panic!("no text") };
        text
    }

    #[test]
    fn a_quote_is_found_as_the_text_reads_without_formatting_and_across_line_breaks() {
        let doc = page("# Deploy\n\nRun the **rollback** step\\\nfirst.\n\nThen wait.");
        assert_eq!(text(&doc, &only(&doc, "the rollback step first")).as_deref(), Some("the rollback step\nfirst"));
        assert_eq!(text(&doc, &only(&doc, "  rollback   step ")).as_deref(), Some("rollback step"));
        // Between blocks as well.
        assert_eq!(text(&doc, &only(&doc, "first. Then")).as_deref(), Some("first.\nThen"));
        assert!(find(&doc, "rollback **step**").1.is_empty());
        assert!(find(&doc, "").1.is_empty());
    }

    #[test]
    fn each_occurrence_is_found_with_the_block_it_starts_in() {
        let doc = page("# Install\n\nRun it.\n\n# Use\n\nRun it.");
        let (blocks, found) = find(&doc, "Run it");
        assert_eq!(found.iter().map(|o| o.top_block).collect::<Vec<_>>(), [1, 3]);
        assert!(matches!(&blocks[2], TopBlock::Heading { level: 1, content } if content == &[Inline::Text { text: "Use".into(), marks: Default::default() }]));
        assert!(matches!(blocks[1], TopBlock::Other));
    }

    #[test]
    fn occurrences_that_overlap_are_each_found() {
        let doc = page("na na na");
        assert_eq!(find(&doc, "na na").1.len(), 2);
    }

    #[test]
    fn the_passage_keeps_to_its_text_while_text_is_typed_before_inside_and_after_it() {
        let doc = page("Deploy on Monday after the review.");
        let anchor = only(&doc, "Monday after");
        let other = copy(&doc);
        let text_there = text_of_block(&other, 0);
        {
            let mut txn = other.transact_mut();
            // After it, inside it and before it, as someone else types.
            text_there.insert(&mut txn, 22, " noon");
            text_there.insert(&mut txn, 16, " just");
            text_there.insert(&mut txn, 9, " next");
            text_there.insert(&mut txn, 0, "Please: ");
        }
        sync(&other, &doc);
        assert_eq!(text_of_block(&doc, 0).get_string(&doc.transact()), "Please: Deploy on next Monday just after noon the review.");
        assert_eq!(text(&doc, &anchor).as_deref(), Some("Monday just after"));

        // Text typed right at its edges stays outside.
        let at_edges = only(&doc, "just");
        {
            let text_there = text_of_block(&doc, 0);
            let mut txn = doc.transact_mut();
            text_there.insert(&mut txn, 34, "!");
            text_there.insert(&mut txn, 30, "(");
        }
        assert_eq!(text(&doc, &at_edges).as_deref(), Some("just"));
    }

    #[test]
    fn a_passage_whose_text_is_deleted_is_no_longer_in_the_page() {
        let doc = page("First.\n\nDeploy on Monday.\n\nLast.");
        let anchor = only(&doc, "on Monday");
        // Partly deleted, what is left stays.
        crate::ydoc::write(&doc, &from_markdown("First.\n\nDeploy Monday.\n\nLast."));
        assert_eq!(text(&doc, &anchor).as_deref(), Some("Monday"));
        crate::ydoc::write(&doc, &from_markdown("First.\n\nDeploy.\n\nLast."));
        assert!(text(&doc, &anchor).is_none());
        // Also when its whole block goes.
        let block = only(&doc, "Deploy");
        crate::ydoc::write(&doc, &from_markdown("First.\n\nLast."));
        assert!(text(&doc, &block).is_none());
    }

    #[test]
    fn an_anchor_is_stored_as_the_editor_encodes_a_relative_position() {
        let doc = page("Deploy on Monday.");
        let anchor = only(&doc, "Monday");
        let (start, end) = anchor.encode();
        let again = Anchor::decode(&start, &end).unwrap();
        assert_eq!(text(&doc, &again).as_deref(), Some("Monday"));
        assert!(Anchor::decode(b"nonsense", &end).is_none());

        // An item's ID and which side it sticks to, as Yjs writes it: tag 0,
        // client, clock, then -1 as a signed varint (0x41). The editor's test
        // in `web/src/lib/passages.test.ts` reads the same bytes.
        let index = StickyIndex::new(yrs::IndexScope::Relative(yrs::ID::new(yrs::ClientID::new(1), 5)), Assoc::Before);
        assert_eq!(index.encode_v1(), [0, 1, 5, 0x41]);
        let index = StickyIndex::new(yrs::IndexScope::Relative(yrs::ID::new(yrs::ClientID::new(1), 5)), Assoc::After);
        assert_eq!(index.encode_v1(), [0, 1, 5, 0]);
    }

    /// Splits the block at the top with this index before the character at
    /// `at`, as the editor does: the rest moves into a new paragraph, made of
    /// new text.
    fn split(doc: &Doc, block: u32, at: u32) {
        let fragment = doc.get_or_insert_xml_fragment("default");
        let text = text_of_block(doc, block);
        let mut txn = doc.transact_mut();
        let words = text.get_string(&txn);
        let rest = words[at as usize..].to_string();
        text.remove_range(&mut txn, at, words.len() as u32 - at);
        let moved = fragment.insert(&mut txn, block + 1, yrs::XmlElementPrelim::empty("paragraph"));
        moved.insert(&mut txn, 0, yrs::XmlTextPrelim::new(rest));
    }

    /// Joins the block at the top with this index to the one before, as the
    /// editor does: its text is made anew at the end of the one before.
    fn join(doc: &Doc, block: u32) {
        let fragment = doc.get_or_insert_xml_fragment("default");
        let (before, joined) = (text_of_block(doc, block - 1), text_of_block(doc, block));
        let mut txn = doc.transact_mut();
        let words = joined.get_string(&txn);
        let end = before.len(&txn);
        before.insert(&mut txn, end, &words);
        fragment.remove_range(&mut txn, block, 1);
    }

    fn placed_text(doc: &Doc, anchor: &Anchor, quote: &str) -> Option<String> {
        match place(doc, anchor, quote) {
            Placed::Kept => text(doc, anchor),
            Placed::Moved(moved) => text(doc, &moved),
            Placed::Gone => None,
        }
    }

    #[test]
    fn a_passage_whose_paragraph_is_split_or_joined_is_found_again_where_its_quote_stands_once() {
        let quote = "Monday after the review";
        // Split before it.
        let doc = page("We deploy on Monday after the review.");
        let anchor = only(&doc, quote);
        split(&doc, 0, 13);
        assert!(text(&doc, &anchor).is_none(), "the positions alone lost it");
        assert_eq!(placed_text(&doc, &anchor, quote).as_deref(), Some("Monday after the review"));

        // Split through its middle.
        let doc = page("We deploy on Monday after the review.");
        let anchor = only(&doc, quote);
        split(&doc, 0, 26);
        assert_eq!(placed_text(&doc, &anchor, quote).as_deref(), Some("Monday after \nthe review"));

        // Joined to the paragraph before.
        let doc = page("First.\n\nWe deploy on Monday after the review.");
        let anchor = only(&doc, quote);
        join(&doc, 1);
        assert_eq!(placed_text(&doc, &anchor, quote).as_deref(), Some("Monday after the review"));
        assert!(matches!(place(&doc, &only(&doc, quote), quote), Placed::Kept));
    }

    #[test]
    fn a_passage_edited_inside_stays_where_it_is_though_its_quote_stands_once_elsewhere() {
        let doc = page("Run it now.\n\nLater, Run it again.");
        let (_, found) = find(&doc, "Run it");
        let anchor = found.into_iter().next().unwrap().anchor;
        {
            let text = text_of_block(&doc, 0);
            let mut txn = doc.transact_mut();
            text.insert(&mut txn, 4, "x");
        }
        assert_eq!(placed_text(&doc, &anchor, "Run it").as_deref(), Some("Run xit"));
    }

    #[test]
    fn a_lost_passage_whose_quote_stands_twice_or_not_at_all_is_no_longer_in_the_page() {
        let doc = page("We deploy on Monday.\n\nBackups run daily.");
        let anchor = only(&doc, "on Monday");
        {
            let text = text_of_block(&doc, 1);
            let mut txn = doc.transact_mut();
            text.insert(&mut txn, 0, "Not on Monday. ");
        }
        split(&doc, 0, 10);
        assert!(matches!(place(&doc, &anchor, "on Monday"), Placed::Gone));

        let doc = page("We deploy on Monday.");
        let anchor = only(&doc, "on Monday");
        crate::ydoc::write(&doc, &from_markdown("We deploy."));
        assert!(matches!(place(&doc, &anchor, "on Monday"), Placed::Gone));
        // Edited inside, what is left stays where it is.
        let doc = page("We deploy on Monday.");
        let anchor = only(&doc, "on Monday");
        crate::ydoc::write(&doc, &from_markdown("We deploy on Mon."));
        assert_eq!(placed_text(&doc, &anchor, "on Monday").as_deref(), Some("on Mon"));
    }

    /// Follows the passages at these occurrences of `quote`, counted from 0, as Threads named after them.
    fn following(doc: &Doc, quote: &str, occurrences: &[usize]) -> Followed {
        let (_, found) = find(doc, quote);
        let stored = occurrences.iter().map(|&at| {
            let (start, end) = found[at].anchor.encode();
            (at.to_string(), quote.to_string(), start, end)
        });
        let mut followed = Followed::default();
        followed.take_in(stored.collect(), doc);
        followed
    }

    /// Which occurrence of its quote, counted from 0, each followed passage is at now; none for one no longer in the Page.
    fn at_occurrences(doc: &Doc, followed: &Followed) -> Vec<Option<usize>> {
        let reading = Reading::of(doc);
        let at = |passage: &FollowedPassage| {
            let start = reading.flat.position(&reading.txn, &passage.anchor.start);
            let found = reading.find(&passage.quote);
            found.iter().position(|occurrence| passage.in_page && Some(occurrence.from) == start && reading.says(&passage.anchor, &passage.quote))
        };
        followed.passages().iter().map(at).collect()
    }

    #[test]
    fn a_followed_passage_of_a_word_that_stands_several_times_keeps_its_place_through_splits_and_joins() {
        let doc = page("Run it now. Then Run it again. And Run it later.");
        let mut followed = following(&doc, "Run", &[1, 2]);
        assert_eq!(at_occurrences(&doc, &followed), [Some(1), Some(2)]);

        // Enter before "Then": both move into a new paragraph, made of new text.
        split(&doc, 0, 12);
        assert!(text(&doc, &followed.passages()[0].anchor).is_none(), "the positions alone lost it");
        assert!(followed.look(&doc), "found at new positions");
        assert_eq!(at_occurrences(&doc, &followed), [Some(1), Some(2)]);
        assert!(!followed.look(&doc), "and they hold from then on");

        // Enter before "And", in the paragraph of the first and after it: only the second moves.
        split(&doc, 1, 19);
        followed.look(&doc);
        assert_eq!(at_occurrences(&doc, &followed), [Some(1), Some(2)]);

        // Backspace at the start of each new paragraph joins them again.
        join(&doc, 1);
        followed.look(&doc);
        assert_eq!(at_occurrences(&doc, &followed), [Some(1), Some(2)]);
        join(&doc, 1);
        followed.look(&doc);
        assert_eq!(at_occurrences(&doc, &followed), [Some(1), Some(2)]);
        assert_eq!(text_of_block(&doc, 0).get_string(&doc.transact()), "Run it now. Then Run it again. And Run it later.");
    }

    #[test]
    fn a_followed_passage_keeps_its_place_while_two_people_edit_at_once() {
        // One presses Enter before "Then" while the other writes another "Run" at the start of the Page.
        let edited_at_once = || {
            let doc = page("Run it now. Then Run it again. And Run it later.");
            let followed = following(&doc, "Run", &[1]);
            let (splitting, typing) = (copy(&doc), copy(&doc));
            split(&splitting, 0, 12);
            text_of_block(&typing, 0).insert(&mut typing.transact_mut(), 0, "Run first. ");
            (doc, followed, splitting, typing)
        };
        let (doc, mut followed, splitting, typing) = edited_at_once();
        sync(&splitting, &doc);
        followed.look(&doc);
        assert_eq!(at_occurrences(&doc, &followed), [Some(1)]);
        sync(&typing, &doc);
        followed.look(&doc);
        assert_eq!(at_occurrences(&doc, &followed), [Some(2)], "the same place, now after one more Run");
        assert_eq!(text_of_block(&doc, 0).get_string(&doc.transact()), "Run first. Run it now. ");

        // In the other order as well.
        let (doc, mut followed, splitting, typing) = edited_at_once();
        sync(&typing, &doc);
        followed.look(&doc);
        sync(&splitting, &doc);
        followed.look(&doc);
        assert_eq!(at_occurrences(&doc, &followed), [Some(2)]);
    }

    #[test]
    fn a_followed_passage_that_is_deleted_is_gone_though_its_word_stands_elsewhere() {
        // Two more places say it.
        let doc = page("Run it now. Then Run it again. And Run it later.");
        let mut followed = following(&doc, "Run", &[1]);
        text_of_block(&doc, 0).remove_range(&mut doc.transact_mut(), 12, 19);
        assert_eq!(text_of_block(&doc, 0).get_string(&doc.transact()), "Run it now. And Run it later.");
        assert!(!followed.look(&doc));
        assert_eq!(at_occurrences(&doc, &followed), [None]);

        // One more place says it: someone who had not followed the passage would take that place for it.
        let doc = page("Run it now. Then Run it again.");
        let mut followed = following(&doc, "Run", &[1]);
        let anchor = find(&doc, "Run").1.remove(1).anchor;
        text_of_block(&doc, 0).remove_range(&mut doc.transact_mut(), 12, 18);
        assert!(matches!(place(&doc, &anchor, "Run"), Placed::Moved(_)));
        followed.look(&doc);
        assert_eq!(at_occurrences(&doc, &followed), [None]);

        // Written again where it was, as when the deletion is undone, it is found by what stood around it.
        text_of_block(&doc, 0).insert(&mut doc.transact_mut(), 12, "Then Run it again.");
        assert!(followed.look(&doc));
        assert_eq!(at_occurrences(&doc, &followed), [Some(1)]);
    }

    #[test]
    fn a_followed_passage_whose_surroundings_stand_twice_is_gone_rather_than_at_the_wrong_place() {
        // Sixteen times the same sentence: around the eighth "Run" stands what stands around the seventh and the ninth.
        let doc = page(vec!["Run it."; 16].join(" ").as_str());
        let mut followed = following(&doc, "Run", &[7]);
        assert_eq!(at_occurrences(&doc, &followed), [Some(7)]);
        split(&doc, 0, 8);
        assert!(!followed.look(&doc));
        assert_eq!(at_occurrences(&doc, &followed), [None]);
    }

    #[test]
    fn a_followed_passage_whose_text_stood_once_is_found_wherever_it_stands_once_again() {
        // Split before it and, in the same change, new text right before it.
        let doc = page("We deploy on Monday after the review.");
        let mut followed = following(&doc, "Monday after the review", &[0]);
        let editor = copy(&doc);
        split(&editor, 0, 13);
        text_of_block(&editor, 1).insert(&mut editor.transact_mut(), 0, "next ");
        sync(&editor, &doc);
        assert!(followed.look(&doc));
        assert_eq!(text(&doc, &followed.passages()[0].anchor).as_deref(), Some("Monday after the review"));
    }

    #[test]
    fn a_followed_passage_split_through_its_middle_is_found_from_the_end_that_is_left() {
        let doc = page("Run it now. Then Run it again.");
        let mut followed = following(&doc, "Run it", &[1]);
        // Enter between "Run" and "it": its start keeps its position, its end is lost.
        split(&doc, 0, 21);
        assert_eq!(text(&doc, &followed.passages()[0].anchor).as_deref(), Some("Run"));
        assert!(followed.look(&doc));
        assert_eq!(text(&doc, &followed.passages()[0].anchor).as_deref(), Some("Run \nit"));
    }

    #[test]
    fn positions_found_again_are_unsaved_until_they_are_stored() {
        let doc = page("Run it now. Then Run it again.");
        let mut followed = following(&doc, "Run", &[1]);
        assert!(followed.unsaved().is_empty());
        split(&doc, 0, 12);
        followed.look(&doc);
        let unsaved = followed.unsaved();
        let (start, end) = followed.passages()[0].anchor.encode();
        assert_eq!(unsaved, [("1".to_string(), start.clone(), end.clone())]);
        // Stored with the old end while a change moved it on: still unsaved.
        followed.saved("1", &start, &find(&doc, "now").1.remove(0).anchor.encode().1);
        assert_eq!(followed.unsaved().len(), 1);
        followed.saved("1", &start, &end);
        assert!(followed.unsaved().is_empty());

        // A Thread that is no longer stored is no longer followed, and a new one is.
        let (other_start, other_end) = find(&doc, "now").1.remove(0).anchor.encode();
        followed.take_in(vec![("now".into(), "now".into(), other_start, other_end)], &doc);
        assert_eq!(followed.passages().iter().map(|passage| passage.thread_id.as_str()).collect::<Vec<_>>(), ["now"]);
    }
}
