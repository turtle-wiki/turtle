//! What a search query says, read from what was typed. Plain words are
//! looked for as they always were; on top of them come `tag:` (or `#`),
//! `title:`, `area:`, `path:`, `status:`, `by:`, `updated:`, `created:`,
//! `has:`, `is:`, `linksto:`, `"exact phrases"`, exclusions with `-` or
//! `NOT`, and alternatives with `OR`. Nothing typed is ever an error: what
//! does not read as any of these is searched as plain words.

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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
    /// The Subtree of a Folder or Page, by its title as written, after as
    /// many of the titles above it as are written, each followed by `/`.
    Path(String),
    /// A Status in the content, by its text as written.
    Status(String),
    /// Who wrote the newest Version, by name as written, or `me`.
    EditedBy(String),
    /// When the newest Version was recorded.
    Updated(Period),
    /// When the Page was created.
    Created(Period),
    /// The Page has an Attachment.
    HasAttachment,
    /// The Page has an open Thread.
    HasComment,
    /// The Page is a Template.
    Template,
    /// The Page links to a Page of this title, as written.
    LinksTo(String),
}

/// A span of time, in seconds since the Unix epoch: from `from` on, and
/// before `until`; open at a side that is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Period {
    pub from: Option<i64>,
    pub until: Option<i64>,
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
const PATH: &str = "path";
const STATUS: &str = "status";
const BY: &str = "by";
const UPDATED: &str = "updated";
const CREATED: &str = "created";
const HAS: &str = "has";
const IS: &str = "is";
const LINKS_TO: &str = "linksto";
const FIELDS: [&str; 11] = [TAG, TITLE, AREA, PATH, STATUS, BY, UPDATED, CREATED, HAS, IS, LINKS_TO];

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
        let start = at;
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
                Some((name, _)) => field_term(name, text, true).unwrap_or_else(|| plain(&chars[start..at].iter().collect::<String>())),
            };
            pieces.push(Piece::Term { excluded, term });
            continue;
        }
        let end = word_end(at);
        let value: String = chars[at..end].iter().collect();
        at = end;
        let term = match field {
            // A value the field does not take is plain words, as typed.
            Some((name, _)) => field_term(name, value, false).unwrap_or_else(|| plain(&chars[start..at].iter().collect::<String>())),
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

/// What a field says with its value, or none when the value is not one it
/// takes, such as `has:something`.
fn field_term(name: &str, value: String, quoted: bool) -> Option<Term> {
    let known = |known: &str| value.trim().to_lowercase() == known;
    Some(match name {
        TITLE if quoted => Term::Phrase { text: value, title_only: true },
        TITLE => Term::Words { text: value, title_only: true, being_typed: false },
        TAG => Term::Tag(value),
        AREA => Term::Area(value),
        PATH => Term::Path(value),
        STATUS => Term::Status(value),
        BY => Term::EditedBy(value),
        UPDATED => Term::Updated(period(&value)?),
        CREATED => Term::Created(period(&value)?),
        HAS if known("attachment") => Term::HasAttachment,
        HAS if known("comment") => Term::HasComment,
        IS if known("template") => Term::Template,
        LINKS_TO => Term::LinksTo(value),
        _ => return None,
    })
}

/// A period as written: a day `2026-01-31`, a month `2026-01` or a year
/// `2026`, in UTC, alone for that period or after `>`, `>=`, `<` or `<=`.
fn period(written: &str) -> Option<Period> {
    let written = written.trim();
    let (comparison, date) = [">=", "<=", ">", "<", ""].into_iter().find_map(|sign| Some((sign, written.strip_prefix(sign)?)))?;
    let (start, end) = days(date)?;
    let (start, end) = (start * DAY, end * DAY);
    Some(match comparison {
        ">" => Period { from: Some(end), until: None },
        ">=" => Period { from: Some(start), until: None },
        "<" => Period { from: None, until: Some(start) },
        "<=" => Period { from: None, until: Some(end) },
        _ => Period { from: Some(start), until: Some(end) },
    })
}

const DAY: i64 = 86_400;

/// The first day of a day, month or year as written, and the first day
/// after it, in days since the Unix epoch.
fn days(date: &str) -> Option<(i64, i64)> {
    let number = |part: &str, digits: usize| {
        (part.len() == digits && part.bytes().all(|byte| byte.is_ascii_digit())).then(|| part.parse::<i64>().ok()).flatten()
    };
    let parts: Vec<&str> = date.split('-').collect();
    let year = number(parts.first()?, 4)?;
    match parts[1..] {
        [] => Some((civil_days(year, 1, 1), civil_days(year + 1, 1, 1))),
        [month] => {
            let month = number(month, 2).filter(|month| (1..=12).contains(month))?;
            let next = if month == 12 { civil_days(year + 1, 1, 1) } else { civil_days(year, month + 1, 1) };
            Some((civil_days(year, month, 1), next))
        }
        [month, day] => {
            let month = number(month, 2).filter(|month| (1..=12).contains(month))?;
            let next_month = if month == 12 { civil_days(year + 1, 1, 1) } else { civil_days(year, month + 1, 1) };
            let first = civil_days(year, month, 1);
            let day = number(day, 2).filter(|day| *day >= 1 && first + day - 1 < next_month)?;
            Some((first + day - 1, first + day))
        }
        _ => None,
    }
}

/// Days since the Unix epoch of a date, after Howard Hinnant's
/// `days_from_civil`.
fn civil_days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The field named at `at`, as one of the constants, and where its value
/// begins; none when no known field with a value is there.
fn field_at(chars: &[char], at: usize) -> Option<(&'static str, usize)> {
    let colon = (at..chars.len()).take_while(|&i| chars[i].is_alphabetic() || chars[i] == ':').find(|&i| chars[i] == ':')?;
    let name: String = chars[at..colon].iter().collect::<String>().to_lowercase();
    let name = FIELDS.into_iter().find(|known| *known == name)?;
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

    /// Seconds since the Unix epoch at the start of a UTC day, from a
    /// calendar: 2026-01-01 is 20454 days after 1970-01-01.
    const JAN_1_2026: i64 = 20_454 * 86_400;
    const FEB_1_2026: i64 = (20_454 + 31) * 86_400;
    const JAN_1_2027: i64 = (20_454 + 365) * 86_400;

    fn period(from: Option<i64>, until: Option<i64>) -> Period {
        Period { from, until }
    }

    #[test]
    fn path_status_by_and_links_to_take_a_word_or_a_quoted_text() {
        assert_eq!(parse("path:Runbooks"), query(all(vec![Term::Path("Runbooks".into())]), vec![]));
        assert_eq!(
            parse(r#"PATH:"Team notes/Runbooks" deploy"#),
            query(all(vec![Term::Path("Team notes/Runbooks".into()), typing("deploy")]), vec![])
        );
        assert_eq!(parse(r#"status:"on track""#), query(all(vec![Term::Status("on track".into())]), vec![]));
        assert_eq!(parse("by:me"), query(all(vec![Term::EditedBy("me".into())]), vec![]));
        assert_eq!(parse(r#"by:"Grace Hopper""#), query(all(vec![Term::EditedBy("Grace Hopper".into())]), vec![]));
        assert_eq!(parse(r#"linksto:"Release plan""#), query(all(vec![Term::LinksTo("Release plan".into())]), vec![]));
    }

    #[test]
    fn has_and_is_take_the_values_they_know() {
        assert_eq!(parse("has:attachment"), query(all(vec![Term::HasAttachment]), vec![]));
        assert_eq!(parse("Has:Comment"), query(all(vec![Term::HasComment]), vec![]));
        assert_eq!(parse("is:template"), query(all(vec![Term::Template]), vec![]));
        assert_eq!(parse("-is:template"), query(vec![], vec![Term::Template]));
        assert_eq!(parse("has:attachment OR has:comment"), query(vec![vec![Term::HasAttachment, Term::HasComment]], vec![]));
    }

    #[test]
    fn a_value_a_field_does_not_take_is_plain_words() {
        assert_eq!(parse("has:foo"), query(all(vec![typing("has:foo")]), vec![]));
        assert_eq!(parse("is:draft deploy"), query(all(vec![words("is:draft"), typing("deploy")]), vec![]));
        assert_eq!(parse("-has:foo"), query(vec![], vec![words("has:foo")]));
        assert_eq!(parse(r#"has:"a b""#), query(all(vec![typing(r#"has:"a b""#)]), vec![]));
        for typed in ["updated:yesterday", "updated:2026-13", "updated:2026-02-30", "created:>", "created:26-01-01", "updated:2026-1-1"] {
            assert_eq!(parse(typed), query(all(vec![typing(typed)]), vec![]), "{typed}");
        }
    }

    #[test]
    fn a_date_is_a_day_a_month_or_a_year_and_may_be_compared() {
        let updated = |typed: &str| match parse(typed).required.as_slice() {
            [alternatives] => match alternatives.as_slice() {
                [Term::Updated(period)] => *period,
                other => panic!("{typed}: {other:?}"),
            },
            other => panic!("{typed}: {other:?}"),
        };
        assert_eq!(updated("updated:2026"), period(Some(JAN_1_2026), Some(JAN_1_2027)));
        assert_eq!(updated("updated:2026-01"), period(Some(JAN_1_2026), Some(FEB_1_2026)));
        assert_eq!(updated("updated:2026-01-01"), period(Some(JAN_1_2026), Some(JAN_1_2026 + 86_400)));
        assert_eq!(updated("updated:2026-12"), period(Some(JAN_1_2027 - 31 * 86_400), Some(JAN_1_2027)));
        assert_eq!(updated("updated:>2026-01-01"), period(Some(JAN_1_2026 + 86_400), None));
        assert_eq!(updated("updated:>=2026-01"), period(Some(JAN_1_2026), None));
        assert_eq!(updated("updated:<2026"), period(None, Some(JAN_1_2026)));
        assert_eq!(updated("updated:<=2026-01"), period(None, Some(FEB_1_2026)));
        assert_eq!(updated("updated:2024-02-29"), period(Some(19_782 * 86_400), Some(19_783 * 86_400)));
        assert_eq!(parse("created:<2025-06-30"), query(all(vec![Term::Created(period(None, Some((20_089 + 180) * 86_400)))]), vec![]));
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
