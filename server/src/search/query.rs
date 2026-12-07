//! What a search query says, read from what was typed. Plain words are
//! looked for as they always were; on top of them come `tag:` (or `#`),
//! `title:`, `area:`, `"exact phrases"`, exclusions with `-` or `NOT`, and
//! alternatives with `OR`. Nothing typed is ever an error: what does not
//! read as any of these is searched as plain words.

/// A query, read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    /// What a Page must match, all of it: each entry is one term, or the
    /// alternatives joined by `OR`, of which one is enough.
    pub required: Vec<Vec<Term>>,
    /// What a Page must not match, none of it.
    pub excluded: Vec<Term>,
}

/// One thing to look for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    /// Words, each of which must match, in the title, the content or an
    /// Attachment's file name; typos and word forms count. With
    /// `title_only`, in the title alone. With `being_typed`, the last word
    /// also matches the words it is the beginning of.
    Words { text: String, title_only: bool, being_typed: bool },
    /// Words next to each other in this order, as written: no typos, no
    /// other word forms. With `title_only`, in the title alone.
    Phrase { text: String, title_only: bool },
    /// A Tag, as written after `tag:` or `#`.
    Tag(String),
    /// An Area, by its name as written.
    Area(String),
}

impl Query {
    /// Every term, required or excluded.
    pub fn terms_mut(&mut self) -> impl Iterator<Item = &mut Term> {
        self.required.iter_mut().flatten().chain(self.excluded.iter_mut())
    }

    /// Every term, required or excluded.
    pub fn terms(&self) -> impl Iterator<Item = &Term> {
        self.required.iter().flatten().chain(self.excluded.iter())
    }
}

/// A piece of the query as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Term { excluded: bool, term: Term },
    /// `OR` on its own.
    Or,
    /// `NOT` on its own.
    Not,
}

/// Field names, written in any case before a colon.
const TAG: &str = "tag";
const TITLE: &str = "title";
const AREA: &str = "area";

/// Reads a query. Never fails: an unknown field, an unclosed quote, or an
/// `OR` or `NOT` with nothing to join is searched as plain words.
pub fn parse(typed: &str) -> Query {
    let mut pieces = pieces(typed);
    // Results show while typing: the last plain word is taken as the
    // beginning of a longer one, even when a Tag follows it, as in
    // "deplo #runbook". A word in quotes or after a field is finished.
    let last_plain = (0..pieces.len()).rev().find(|&index| {
        let after_not = index > 0 && pieces[index - 1] == Piece::Not;
        !after_not && matches!(pieces[index], Piece::Term { excluded: false, term: Term::Words { title_only: false, .. } })
    });
    if let Some(Piece::Term { term: Term::Words { being_typed, .. }, .. }) = last_plain.map(|index| &mut pieces[index]) {
        *being_typed = true;
    }
    let mut query = Query::default();
    // Whether the last required entry may take an alternative after `OR`.
    let mut joinable = false;
    let mut pieces = pieces.into_iter().peekable();
    while let Some(piece) = pieces.next() {
        match piece {
            Piece::Not => match pieces.next_if(|next| matches!(next, Piece::Term { .. })) {
                Some(Piece::Term { term, .. }) => {
                    query.excluded.push(term);
                    joinable = false;
                }
                _ => {
                    query.required.push(vec![plain("NOT")]);
                    joinable = true;
                }
            },
            Piece::Or => match pieces.next_if(|next| joinable && matches!(next, Piece::Term { excluded: false, .. })) {
                Some(Piece::Term { term, .. }) => {
                    query.required.last_mut().expect("joinable after a required entry").push(term);
                }
                _ => {
                    query.required.push(vec![plain("OR")]);
                    joinable = true;
                }
            },
            Piece::Term { excluded: true, term } => {
                query.excluded.push(term);
                joinable = false;
            }
            Piece::Term { excluded: false, term } => {
                query.required.push(vec![term]);
                joinable = true;
            }
        }
    }
    query
}

fn plain(text: &str) -> Term {
    Term::Words { text: text.to_string(), title_only: false, being_typed: false }
}

/// Opens a phrase: the straight quote, and the curved ones keyboards and
/// autocorrection put in English and German text.
fn opens(c: char) -> bool {
    matches!(c, '"' | '“' | '„')
}

fn closes(c: char) -> bool {
    matches!(c, '"' | '“' | '”')
}

/// Splits what was typed into pieces.
fn pieces(typed: &str) -> Vec<Piece> {
    let chars: Vec<char> = typed.chars().collect();
    let mut pieces = Vec::new();
    let mut at = 0;
    loop {
        while at < chars.len() && chars[at].is_whitespace() {
            at += 1;
        }
        if at == chars.len() {
            return pieces;
        }
        let word_end = |from: usize| (from..chars.len()).find(|&i| chars[i].is_whitespace()).unwrap_or(chars.len());
        let excluded = chars[at] == '-' && chars.get(at + 1).is_some_and(|c| !c.is_whitespace());
        if excluded {
            at += 1;
        }
        let field = field_at(&chars, at);
        if let Some((_, after)) = field {
            at = after;
        }
        if opens(chars[at]) {
            let Some(close) = (at + 1..chars.len()).find(|&i| closes(chars[i])) else {
                // An unclosed quote: the rest is plain words, still being typed.
                let rest: String = chars[at + 1..].iter().collect();
                pieces.push(Piece::Term { excluded: false, term: plain(&rest) });
                return pieces;
            };
            let text: String = chars[at + 1..close].iter().collect();
            at = close + 1;
            if text.trim().is_empty() {
                // `""` asks for nothing, and `title:""` is no field either.
                if let Some((name, _)) = field {
                    pieces.push(Piece::Term { excluded, term: plain(name) });
                }
                continue;
            }
            let term = match field {
                None => Term::Phrase { text, title_only: false },
                Some((TITLE, _)) => Term::Phrase { text, title_only: true },
                Some((TAG, _)) => Term::Tag(text),
                Some((_, _)) => Term::Area(text),
            };
            pieces.push(Piece::Term { excluded, term });
            continue;
        }
        let end = word_end(at);
        let value: String = chars[at..end].iter().collect();
        at = end;
        let term = match field {
            Some((TITLE, _)) => Term::Words { text: value, title_only: true, being_typed: false },
            Some((TAG, _)) => Term::Tag(value),
            Some((_, _)) => Term::Area(value),
            None if !excluded && value == "OR" => {
                pieces.push(Piece::Or);
                continue;
            }
            None if !excluded && value == "NOT" => {
                pieces.push(Piece::Not);
                continue;
            }
            None => match value.strip_prefix('#') {
                Some(tag) if !tag.is_empty() => Term::Tag(tag.to_string()),
                _ => plain(&value),
            },
        };
        pieces.push(Piece::Term { excluded, term });
    }
}

/// The field named at `at`, as one of the constants, and where its value
/// begins; none when no known field with a value is there.
fn field_at(chars: &[char], at: usize) -> Option<(&'static str, usize)> {
    let colon = (at..chars.len()).take_while(|&i| chars[i].is_alphabetic() || chars[i] == ':').find(|&i| chars[i] == ':')?;
    let name: String = chars[at..colon].iter().collect::<String>().to_lowercase();
    let name = [TAG, TITLE, AREA].into_iter().find(|known| *known == name)?;
    // A field with no value is a plain word.
    let value = colon + 1;
    (value < chars.len() && !chars[value].is_whitespace()).then_some((name, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Term {
        Term::Words { text: text.into(), title_only: false, being_typed: false }
    }

    fn typing(text: &str) -> Term {
        Term::Words { text: text.into(), title_only: false, being_typed: true }
    }

    fn phrase(text: &str) -> Term {
        Term::Phrase { text: text.into(), title_only: false }
    }

    fn title(text: &str) -> Term {
        Term::Words { text: text.into(), title_only: true, being_typed: false }
    }

    fn tag(text: &str) -> Term {
        Term::Tag(text.into())
    }

    fn area(text: &str) -> Term {
        Term::Area(text.into())
    }

    fn all(terms: Vec<Term>) -> Vec<Vec<Term>> {
        terms.into_iter().map(|term| vec![term]).collect()
    }

    fn query(required: Vec<Vec<Term>>, excluded: Vec<Term>) -> Query {
        Query { required, excluded }
    }

    #[test]
    fn plain_words_are_each_required_and_the_last_is_being_typed() {
        assert_eq!(parse("deploy blue gre"), query(all(vec![words("deploy"), words("blue"), typing("gre")]), vec![]));
        assert_eq!(parse("  "), Query::default());
    }

    #[test]
    fn a_tag_is_written_with_its_field_or_with_a_hash() {
        assert_eq!(parse("tag:runbook"), query(all(vec![tag("runbook")]), vec![]));
        assert_eq!(parse("TAG:Runbook"), query(all(vec![tag("Runbook")]), vec![]));
        assert_eq!(parse("deplo #runbook"), query(all(vec![typing("deplo"), tag("runbook")]), vec![]));
        assert_eq!(parse(r#"tag:"on call""#), query(all(vec![tag("on call")]), vec![]));
    }

    #[test]
    fn title_and_area_take_a_word_or_a_quoted_name() {
        assert_eq!(parse("title:deploy"), query(all(vec![title("deploy")]), vec![]));
        assert_eq!(
            parse(r#"title:"blue green""#),
            query(all(vec![Term::Phrase { text: "blue green".into(), title_only: true }]), vec![])
        );
        assert_eq!(parse("Area:Handbook"), query(all(vec![area("Handbook")]), vec![]));
        assert_eq!(parse(r#"area:"Team notes" budget"#), query(all(vec![area("Team notes"), typing("budget")]), vec![]));
    }

    #[test]
    fn a_word_after_a_field_or_in_quotes_is_finished() {
        assert_eq!(parse("title:dep"), query(all(vec![title("dep")]), vec![]));
        assert_eq!(parse(r#""blue green""#), query(all(vec![phrase("blue green")]), vec![]));
        assert_eq!(parse("„blaue Wiese“ “curly”"), query(all(vec![phrase("blaue Wiese"), phrase("curly")]), vec![]));
    }

    #[test]
    fn a_minus_or_not_excludes() {
        assert_eq!(
            parse(r#"deploy -draft -tag:old -#wip -"a phrase" -title:x NOT legacy"#),
            query(
                all(vec![typing("deploy")]),
                vec![words("draft"), tag("old"), tag("wip"), phrase("a phrase"), title("x"), words("legacy")]
            )
        );
    }

    #[test]
    fn or_joins_the_terms_on_either_side() {
        assert_eq!(parse("kafka OR rabbitmq"), query(vec![vec![words("kafka"), typing("rabbitmq")]], vec![]));
        assert_eq!(
            parse("deploy #runbook OR #howto OR title:guide"),
            query(vec![vec![typing("deploy")], vec![tag("runbook"), tag("howto"), title("guide")]], vec![])
        );
    }

    #[test]
    fn only_capital_or_and_not_are_operators() {
        assert_eq!(parse("this or that not"), query(all(vec![words("this"), words("or"), words("that"), typing("not")]), vec![]));
    }

    #[test]
    fn an_unknown_field_is_plain_words() {
        assert_eq!(parse("foo:bar"), query(all(vec![typing("foo:bar")]), vec![]));
        assert_eq!(parse("https://example.com"), query(all(vec![typing("https://example.com")]), vec![]));
    }

    #[test]
    fn a_field_without_a_value_is_a_plain_word() {
        assert_eq!(parse("title:"), query(all(vec![typing("title:")]), vec![]));
        assert_eq!(parse("tag: runbook"), query(all(vec![words("tag:"), typing("runbook")]), vec![]));
        assert_eq!(parse(r#"title:"""#), query(all(vec![typing("title")]), vec![]));
        assert_eq!(parse(r#""" deploy"#), query(all(vec![typing("deploy")]), vec![]));
    }

    #[test]
    fn an_unclosed_quote_is_plain_words_still_being_typed() {
        assert_eq!(parse(r#"deploy "blue gre"#), query(all(vec![words("deploy"), typing("blue gre")]), vec![]));
        assert_eq!(parse(r#"-title:"blue gre"#), query(all(vec![typing("blue gre")]), vec![]));
    }

    #[test]
    fn a_dangling_minus_or_not_is_plain_words() {
        assert_eq!(parse("deploy -"), query(all(vec![words("deploy"), typing("-")]), vec![]));
        assert_eq!(parse("deploy NOT"), query(all(vec![typing("deploy"), words("NOT")]), vec![]));
        assert_eq!(parse("NOT OR"), query(all(vec![words("NOT"), words("OR")]), vec![]));
    }

    #[test]
    fn a_dangling_or_is_plain_words() {
        assert_eq!(parse("kafka OR"), query(all(vec![typing("kafka"), words("OR")]), vec![]));
        assert_eq!(parse("OR kafka"), query(all(vec![words("OR"), typing("kafka")]), vec![]));
        // An exclusion is no alternative.
        assert_eq!(parse("kafka OR -rabbitmq"), query(all(vec![typing("kafka"), words("OR")]), vec![words("rabbitmq")]));
        assert_eq!(parse("-kafka OR rabbitmq"), query(all(vec![words("OR"), typing("rabbitmq")]), vec![words("kafka")]));
    }
}
