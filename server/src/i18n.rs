//! The texts the server writes for people, in their language: the mails it
//! sends and the sentences an operation is refused with. They come from
//! `server/i18n/<language>.json`, written in the format of the web app's
//! catalogue (`web/src/i18n`), so translation tools read both: a key, and a
//! text with `{name}` where a value is filled in. English is the source and
//! the fallback for a text not translated.
//!
//! A refusal is made in English where it happens and keeps that sentence as
//! its identity; it is translated on its way to the caller by finding the
//! English text it was made from. Operation descriptions, log lines and what
//! Tokens and MCP receive stay English.

use crate::ops::accounts::InterfaceLanguage;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The catalogues Turtle is built with.
static TEXTS: LazyLock<Texts> = LazyLock::new(|| {
    Texts::parse(include_str!("../i18n/en.json"), &[(InterfaceLanguage::De, include_str!("../i18n/de.json"))])
        .expect("the server's catalogues are well formed")
});

/// The text `key` in `language`, with `values` filled in. A key English
/// lacks is a mistake in Turtle, caught by its tests.
pub fn text(language: InterfaceLanguage, key: &str, values: &[(&str, &str)]) -> String {
    TEXTS.text(language, key, values)
}

/// A sentence an operation was refused with, in `language`. Unchanged when
/// the catalogue does not know it or has no translation for it.
pub fn refusal(language: InterfaceLanguage, english: &str) -> String {
    TEXTS.refusal(language, english)
}

/// The language a browser asks for in `Accept-Language` that Turtle has,
/// taking the most preferred first; English if it has none of them.
pub fn from_accept_language(header: Option<&str>) -> InterfaceLanguage {
    let mut asked: Vec<(f32, &str)> = header
        .unwrap_or_default()
        .split(',')
        .filter_map(|entry| {
            let mut parts = entry.split(';');
            let tag = parts.next()?.trim();
            let quality = parts
                .filter_map(|part| part.trim().strip_prefix("q="))
                .find_map(|quality| quality.trim().parse::<f32>().ok())
                .unwrap_or(1.0);
            (!tag.is_empty() && quality > 0.0).then_some((quality, tag))
        })
        .collect();
    // Stable, so of equally preferred languages the first written wins.
    asked.sort_by(|a, b| b.0.total_cmp(&a.0));
    asked
        .into_iter()
        .find_map(|(_, tag)| InterfaceLanguage::from_code(&tag.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase()))
        .unwrap_or(InterfaceLanguage::En)
}

/// A text split where values are filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Value(String),
}

/// English and its translations.
pub struct Texts {
    english: HashMap<String, Vec<Part>>,
    translations: HashMap<InterfaceLanguage, HashMap<String, Vec<Part>>>,
    /// The key of each English text without values, by the text.
    fixed: HashMap<String, String>,
    /// The English texts with values, by key, most specific first: the one
    /// with the most fixed words is the one meant where several fit.
    templates: Vec<(String, Vec<Part>)>,
}

impl Texts {
    /// Reads English and the translations, each a JSON object from key to text.
    pub fn parse(english: &str, translations: &[(InterfaceLanguage, &str)]) -> Result<Texts, String> {
        let english = catalogue(english)?;
        let mut fixed = HashMap::new();
        let mut templates = Vec::new();
        // Only refusals are looked up by their sentence; a mail's text is
        // never one, and a refusal must not be taken for a piece of a mail.
        for (key, parts) in english.iter().filter(|(key, _)| key.starts_with("error.")) {
            if parts.iter().any(|part| matches!(part, Part::Value(_))) {
                templates.push((key.clone(), parts.clone()));
            } else {
                fixed.insert(render(parts, &[]), key.clone());
            }
        }
        let fixed_length = |parts: &[Part]| -> usize {
            parts.iter().map(|part| if let Part::Text(text) = part { text.chars().count() } else { 0 }).sum()
        };
        templates.sort_by(|(a_key, a), (b_key, b)| fixed_length(b).cmp(&fixed_length(a)).then(a_key.cmp(b_key)));
        let translations = translations
            .iter()
            .map(|(language, json)| Ok((*language, catalogue(json)?)))
            .collect::<Result<_, String>>()?;
        Ok(Texts { english, translations, fixed, templates })
    }

    /// The keys a translation has that English lacks, and those whose
    /// values differ from English's, each with what is wrong.
    #[cfg(test)]
    pub fn mistakes(&self) -> Vec<String> {
        let mut mistakes = Vec::new();
        for (language, translation) in &self.translations {
            for (key, parts) in translation {
                match self.english.get(key) {
                    None => mistakes.push(format!("{}: {key} is not in English", language.code())),
                    Some(english) if value_names(english) != value_names(parts) && !parts.is_empty() => {
                        mistakes.push(format!("{}: {key} fills in other values than English", language.code()))
                    }
                    Some(_) => {}
                }
            }
        }
        mistakes.sort();
        mistakes
    }

    /// Whether English has this text, as one without values or as one a
    /// text with values fits.
    #[cfg(test)]
    pub fn knows(&self, english: &str) -> bool {
        self.key_of(english).is_some()
    }

    pub fn text(&self, language: InterfaceLanguage, key: &str, values: &[(&str, &str)]) -> String {
        let english = self.english.get(key).unwrap_or_else(|| panic!("the server's catalogue has no text {key}"));
        render(self.in_language(language, key).unwrap_or(english), values)
    }

    pub fn refusal(&self, language: InterfaceLanguage, english: &str) -> String {
        if language == InterfaceLanguage::En {
            return english.to_string();
        }
        let Some((key, values)) = self.key_of(english) else {
            return english.to_string();
        };
        match self.in_language(language, &key) {
            Some(translated) => {
                let values: Vec<(&str, &str)> = values.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
                render(translated, &values)
            }
            None => english.to_string(),
        }
    }

    /// The translation of `key`, if it has one that is not empty, as
    /// translation tools write a text not yet translated.
    fn in_language(&self, language: InterfaceLanguage, key: &str) -> Option<&Vec<Part>> {
        self.translations.get(&language)?.get(key).filter(|parts| !parts.is_empty())
    }

    /// The key of the English text `english` was made from, with the values
    /// filled into it.
    fn key_of(&self, english: &str) -> Option<(String, Vec<(String, String)>)> {
        if let Some(key) = self.fixed.get(english) {
            return Some((key.clone(), Vec::new()));
        }
        let mut tries = MATCH_TRIES;
        self.templates.iter().find_map(|(key, parts)| {
            if let Some(Part::Text(last)) = parts.last() {
                if !english.ends_with(last.as_str()) {
                    return None;
                }
            }
            let mut values = Vec::new();
            fits(parts, english, &mut values, &mut tries).then(|| {
                let values = values.into_iter().map(|(name, value)| (name.to_string(), value.to_string())).collect();
                (key.clone(), values)
            })
        })
    }
}

/// How many places a refusal's values may be tried to end at before it is
/// left as it is: a sentence Turtle made fits in a few, one made to be slow
/// to match does not get more.
const MATCH_TRIES: usize = 256;

/// Reads one catalogue.
fn catalogue(json: &str) -> Result<HashMap<String, Vec<Part>>, String> {
    let texts: HashMap<String, String> = serde_json::from_str(json).map_err(|error| error.to_string())?;
    texts
        .into_iter()
        .map(|(key, text)| {
            let parts = parts(&text).map_err(|error| format!("{key}: {error}"))?;
            Ok((key, parts))
        })
        .collect()
}

/// Splits a text where values are filled in. Only plain `{name}` values are
/// written in the server's texts; plural and select forms are not.
fn parts(text: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        if open > 0 {
            parts.push(Part::Text(rest[..open].to_string()));
        }
        let close = rest[open..].find('}').ok_or("a { is not closed")? + open;
        let name = &rest[open + 1..close];
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Err(format!("{{{name}}} is not a value"));
        }
        if matches!(parts.last(), Some(Part::Value(_))) {
            return Err("two values follow each other without a word between them".into());
        }
        parts.push(Part::Value(name.to_string()));
        rest = &rest[close + 1..];
    }
    if rest.contains('}') {
        return Err("a } is not opened".into());
    }
    if !rest.is_empty() {
        parts.push(Part::Text(rest.to_string()));
    }
    Ok(parts)
}

#[cfg(test)]
fn value_names(parts: &[Part]) -> std::collections::BTreeSet<&str> {
    parts.iter().filter_map(|part| if let Part::Value(name) = part { Some(name.as_str()) } else { None }).collect()
}

fn render(parts: &[Part], values: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for part in parts {
        match part {
            Part::Text(text) => out.push_str(text),
            Part::Value(name) => match values.iter().find(|(known, _)| known == name) {
                Some((_, value)) => out.push_str(value),
                None => {
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            },
        }
    }
    out
}

/// Whether `text` is `parts` with values filled in, collecting them. A
/// value named twice holds the same both times. A value ends only where the
/// text after it occurs, and `tries` bounds how many ends are tried, so
/// that a long sentence costs about as much as searching it a few times.
fn fits<'p, 't>(parts: &'p [Part], text: &'t str, values: &mut Vec<(&'p str, &'t str)>, tries: &mut usize) -> bool {
    match parts.split_first() {
        None => text.is_empty(),
        Some((Part::Text(fixed), rest)) => {
            text.strip_prefix(fixed.as_str()).is_some_and(|text| fits(rest, text, values, tries))
        }
        Some((Part::Value(name), rest)) => {
            if let Some(&(_, value)) = values.iter().find(|(known, _)| known == name) {
                return text.strip_prefix(value).is_some_and(|text| fits(rest, text, values, tries));
            }
            let next = match rest.first() {
                Some(Part::Text(next)) => next.as_str(),
                // A value is never followed by another one, so this is the last part.
                _ => {
                    values.push((name, text));
                    return true;
                }
            };
            let mut from = 0;
            while let Some(at) = text[from..].find(next) {
                if *tries == 0 {
                    return false;
                }
                *tries -= 1;
                let end = from + at;
                values.push((name, &text[..end]));
                if fits(rest, &text[end..], values, tries) {
                    return true;
                }
                values.pop();
                from = end + next.chars().next().map_or(1, char::len_utf8);
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use InterfaceLanguage::{De, En};

    fn texts(english: &str, german: &str) -> Texts {
        Texts::parse(english, &[(De, german)]).unwrap()
    }

    #[test]
    fn a_text_is_filled_in_in_the_language_asked_for() {
        let texts = texts(
            r#"{"mail.invite": "{inviter} invites you to Turtle"}"#,
            r#"{"mail.invite": "{inviter} lädt dich zu Turtle ein"}"#,
        );
        assert_eq!(texts.text(De, "mail.invite", &[("inviter", "Ada")]), "Ada lädt dich zu Turtle ein");
        assert_eq!(texts.text(En, "mail.invite", &[("inviter", "Ada")]), "Ada invites you to Turtle");
    }

    #[test]
    fn a_refusal_is_found_by_its_english_sentence_values_and_all() {
        let texts = texts(
            r#"{
                "error.title": "Enter a title.",
                "error.group_taken": "There already is a Group called {name}. Choose another name.",
                "error.sections": "{count} Sections are headed “{heading}”. Say which with an occurrence from 1 to {count}."
            }"#,
            r#"{
                "error.title": "Gib einen Titel ein.",
                "error.group_taken": "Es gibt schon eine Gruppe namens {name}. Wähle einen anderen Namen.",
                "error.sections": "{count} Abschnitte heißen „{heading}“. Gib mit einer Nummer von 1 bis {count} an, welcher."
            }"#,
        );
        assert_eq!(texts.refusal(De, "Enter a title."), "Gib einen Titel ein.");
        assert_eq!(
            texts.refusal(De, "There already is a Group called Design. Choose another. Choose another name."),
            "Es gibt schon eine Gruppe namens Design. Choose another. Wähle einen anderen Namen."
        );
        assert_eq!(
            texts.refusal(De, "2 Sections are headed “Notes”. Say which with an occurrence from 1 to 2."),
            "2 Abschnitte heißen „Notes“. Gib mit einer Nummer von 1 bis 2 an, welcher."
        );
        assert_eq!(texts.refusal(En, "Enter a title."), "Enter a title.");
    }

    #[test]
    fn a_sentence_not_translated_or_not_known_stays_english() {
        let texts = texts(
            r#"{"error.title": "Enter a title.", "error.name": "Enter a name.", "error.tag": "Enter a Tag."}"#,
            r#"{"error.title": "Gib einen Titel ein.", "error.tag": ""}"#,
        );
        assert_eq!(texts.refusal(De, "Enter a name."), "Enter a name.");
        assert_eq!(texts.refusal(De, "Enter a Tag."), "Enter a Tag.");
        assert_eq!(texts.refusal(De, "Something Turtle never says."), "Something Turtle never says.");
        assert_eq!(texts.text(De, "error.name", &[]), "Enter a name.");
    }

    #[test]
    fn of_two_texts_that_fit_the_more_specific_one_is_taken() {
        let texts = texts(
            r#"{"error.any": "There is no {what}.", "error.page": "There is no Page {title}."}"#,
            r#"{"error.any": "Es gibt kein {what}.", "error.page": "Es gibt keine Seite {title}."}"#,
        );
        assert_eq!(texts.refusal(De, "There is no Page Setup."), "Es gibt keine Seite Setup.");
        assert_eq!(texts.refusal(De, "There is no Area."), "Es gibt kein Area.");
    }

    #[test]
    fn a_long_refusal_is_matched_quickly() {
        let heading = format!("{} Sections are headed \u{201c}", "a ".repeat(100_000));
        let sentence = format!("No Section is headed \u{201c}{heading}\u{201d}. This Page has no headings.");
        let started = std::time::Instant::now();
        assert_eq!(refusal(En, &sentence), sentence);
        let german = refusal(De, &sentence);
        assert!(german != sentence && german.contains(&heading), "{german}");
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "took {:?}", started.elapsed());
    }

    #[test]
    fn a_value_may_be_empty() {
        let texts = texts(
            r#"{"error.none": "No Section is headed \u201c{heading}\u201d."}"#,
            r#"{"error.none": "Kein Abschnitt heißt \u201e{heading}\u201c."}"#,
        );
        assert_eq!(texts.refusal(De, "No Section is headed \u{201c}\u{201d}."), "Kein Abschnitt heißt \u{201e}\u{201c}.");
    }

    #[test]
    fn a_refusal_is_never_taken_for_a_mail_text() {
        let texts = texts(
            r#"{"mail.place.area": "the Area {area}"}"#,
            r#"{"mail.place.area": "Bereich {area}"}"#,
        );
        assert_eq!(texts.refusal(De, "the Area Engineering"), "the Area Engineering");
    }

    #[test]
    fn a_translation_with_a_key_english_lacks_or_other_values_is_a_mistake() {
        let texts = texts(
            r#"{"error.title": "Enter a title.", "error.taken": "There already is a Group called {name}."}"#,
            r#"{"error.titel": "Gib einen Titel ein.", "error.taken": "Es gibt schon eine Gruppe namens {group}."}"#,
        );
        assert_eq!(
            texts.mistakes(),
            ["de: error.taken fills in other values than English", "de: error.titel is not in English"]
        );
    }

    #[test]
    fn a_text_that_is_not_well_formed_is_refused() {
        assert!(Texts::parse(r#"{"a": "Open {"}"#, &[]).is_err());
        assert!(Texts::parse(r#"{"a": "{count, plural, one {#} other {#}}"}"#, &[]).is_err());
        assert!(Texts::parse(r#"{"a": "{one}{two}"}"#, &[]).is_err());
    }

    #[test]
    fn the_browser_s_most_preferred_language_turtle_has_is_taken() {
        assert_eq!(from_accept_language(Some("de-DE,de;q=0.9,en;q=0.8")), De);
        assert_eq!(from_accept_language(Some("fr-FR, en;q=0.5, de;q=0.7")), De);
        assert_eq!(from_accept_language(Some("fr, it")), En);
        assert_eq!(from_accept_language(Some("en-GB,de")), En);
        assert_eq!(from_accept_language(Some("de;q=0")), En);
        assert_eq!(from_accept_language(Some("de_DE")), De);
        assert_eq!(from_accept_language(None), En);
    }

    #[test]
    fn the_catalogues_turtle_is_built_with_have_no_mistakes() {
        assert_eq!(TEXTS.mistakes(), Vec::<String>::new());
    }

    /// The sentences the server's code makes an `OpError` with right where it
    /// makes one, or with a closure named `invalid`, by the file they are in:
    /// a sentence made elsewhere, such as in a constant, is not found.
    fn refusals_in_the_code() -> Vec<(String, String)> {
        let mut found = Vec::new();
        let mut directories = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(&directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    directories.push(path);
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "rs") {
                    continue;
                }
                let code = std::fs::read_to_string(&path).unwrap();
                // Tests make up refusals of their own.
                let code = code.split("\n#[cfg(test)]\nmod tests").next().unwrap();
                for start in ["OpError::NotFound(", "OpError::NotPermitted(", "OpError::InvalidInput(", "OpError::Conflict(", "invalid("] {
                    for (at, _) in code.match_indices(start) {
                        let rest = code[at + start.len()..].trim_start();
                        let rest = rest.strip_prefix("format!(").map_or(rest, str::trim_start);
                        if let Some(sentence) = rest.strip_prefix('"').and_then(string_literal) {
                            found.push((path.display().to_string(), sentence));
                        }
                    }
                }
            }
        }
        found
    }

    /// The string a Rust literal holds, from just after its opening quote.
    fn string_literal(code: &str) -> Option<String> {
        let mut text = String::new();
        let mut chars = code.chars();
        loop {
            match chars.next()? {
                '"' => return Some(text),
                '\\' => match chars.next()? {
                    'n' => text.push('\n'),
                    // A line continued: the next line's indentation is left out.
                    '\n' => chars = chars.as_str().trim_start().chars(),
                    'u' => {
                        let rest = chars.as_str();
                        let close = rest.find('}')?;
                        text.push(char::from_u32(u32::from_str_radix(&rest[1..close], 16).ok()?)?);
                        chars = rest[close + 1..].chars();
                    }
                    other => text.push(other),
                },
                other => text.push(other),
            }
        }
    }

    #[test]
    fn every_refusal_the_code_makes_is_in_the_english_catalogue() {
        let refusals = refusals_in_the_code();
        assert!(refusals.len() > 100, "the refusals were not found: {refusals:?}");
        let missing: Vec<String> = refusals
            .into_iter()
            .filter(|(_, sentence)| !TEXTS.knows(sentence))
            .map(|(file, sentence)| format!("{file}: {sentence}"))
            .collect();
        assert!(missing.is_empty(), "add these to server/i18n/en.json:\n{}", missing.join("\n"));
    }
}
