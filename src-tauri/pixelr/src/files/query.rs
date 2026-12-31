// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! What is typed into the search, taken apart (pure). Beside words there can
//! be what a file has to be: `holiday type:pictures size:>10mb date:week`,
//! or the same in Russian: `вид:картинки размер:>10мб дата:неделя`.
//! No file can have a ":" in its name, so none of it is ever meant as one. The
//! buttons of the search write the same into the box: there is one truth.

use super::kinds::Genre;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Query {
    /// As they were typed.
    pub words: Vec<String>,
    /// Any of these, in small letters.
    endings: Vec<String>,
    genre: Option<Genre>,
    /// From and to, both included.
    pub size: Option<(u64, u64)>,
    /// Days since 1970, both included.
    pub days: Option<(i64, i64)>,
}

/// What a file has to say for itself.
#[derive(Clone, Copy)]
pub struct Facts {
    pub is_dir: bool,
    pub size: u64,
    /// The day it came or was changed last.
    pub day: i64,
}

pub const TYPE: &str = "type";
pub const SIZE: &str = "size";
pub const DATE: &str = "date";

/// The part before the ":", under its usual name, and what comes after.
fn part(token: &str) -> Option<(&'static str, &str)> {
    let (key, value) = token.split_once(':')?;
    let key = match key.to_lowercase().as_str() {
        "type" | "kind" | "ext" | "вид" | "тип" => TYPE,
        "size" | "размер" => SIZE,
        "date" | "day" | "modified" | "дата" => DATE,
        _ => return None,
    };
    Some((key, value))
}

/// The same text with another value for one of the parts, or without it. After
/// a value one can go on typing.
pub fn with(text: &str, key: &str, value: Option<&str>) -> String {
    let kept = text.split_whitespace().filter(|t| part(t).is_none_or(|(k, _)| k != key)).map(str::to_string);
    kept.chain(value.map(|v| format!("{key}:{v} "))).collect::<Vec<_>>().join(" ")
}

/// What is typed for one of the parts.
pub fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.split_whitespace().filter_map(part).filter(|(k, _)| *k == key).map(|(_, v)| v).next_back()
}

impl Query {
    pub fn read(text: &str, today: i64) -> Query {
        let mut q = Query::default();
        for token in text.split_whitespace() {
            match part(token) {
                // One that isn't finished yet says nothing.
                Some((TYPE, v)) => match Genre::named(&v.to_lowercase()) {
                    Some(g) => q.genre = Some(g),
                    None => q.endings.extend(v.to_lowercase().split(',').map(|e| e.trim_start_matches(['*', '.']).to_string()).filter(|e| !e.is_empty())),
                },
                Some((SIZE, v)) => q.size = sizes(&v.to_lowercase()).or(q.size),
                Some((DATE, v)) => q.days = days(&v.to_lowercase(), today).or(q.days),
                _ if token.contains('*') => q.pattern(token),
                _ => q.words.push(token.to_string()),
            }
        }
        q
    }

    /// `*.pdf`, `report*.docx`: an ending, and words.
    fn pattern(&mut self, token: &str) {
        let parts: Vec<&str> = token.split('*').collect();
        let (last, rest) = parts.split_last().unwrap_or((&"", &[]));
        let end = last.strip_prefix('.').filter(|e| !e.is_empty() && !e.contains('.'));
        self.endings.extend(end.map(str::to_lowercase));
        let words = rest.iter().chain(end.is_none().then_some(last)).filter(|w| !w.trim_matches('.').is_empty());
        self.words.extend(words.map(|w| w.to_string()));
    }

    /// Nothing is asked for.
    pub fn is_empty(&self) -> bool {
        *self == Query::default()
    }

    /// Whether more is asked than words.
    pub fn is_picky(&self) -> bool {
        Query { words: Vec::new(), ..self.clone() } != Query::default()
    }

    /// Whether the file is what is asked for, beside the words.
    /// `name`: in small letters.
    pub fn takes(&self, name: &str, f: Facts) -> bool {
        self.takes_name(name.as_bytes(), f.is_dir) && self.size.is_none_or(|(from, to)| !f.is_dir && (from..=to).contains(&f.size)) && self.days.is_none_or(|(from, to)| (from..=to).contains(&f.day))
    }

    /// The same by the name alone.
    pub fn takes_name(&self, name: &[u8], is_dir: bool) -> bool {
        if self.genre.is_none() && self.endings.is_empty() {
            return true;
        }
        let end = if is_dir { &[][..] } else { name.iter().rposition(|b| *b == b'.').filter(|i| *i > 0).map_or(&[][..], |i| &name[i + 1..]) };
        let genre = self.genre.is_none_or(|g| if is_dir { g == Genre::Folder } else { Genre::of_ending(end) == g });
        genre && (self.endings.is_empty() || (!is_dir && self.endings.iter().any(|e| e.as_bytes() == end)))
    }
}

/// "100mb" in bytes.
fn bytes(text: &str) -> Option<u64> {
    let at = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    let n: f64 = text[..at].parse().ok()?;
    let unit = match &text[at..] {
        "" | "b" | "б" => 0,
        "k" | "kb" | "к" | "кб" => 1,
        "m" | "mb" | "м" | "мб" => 2,
        "g" | "gb" | "г" | "гб" => 3,
        "t" | "tb" | "т" | "тб" => 4,
        _ => return None,
    };
    Some((n * 1024f64.powi(unit)) as u64)
}

/// `>10mb`, `<1gb`, `10mb..1gb`, `empty`, and `10mb` for about that much.
fn sizes(text: &str) -> Option<(u64, u64)> {
    if text == "empty" || text == "0" {
        return Some((0, 0));
    }
    if let Some(v) = text.strip_prefix('>') {
        return Some((bytes(v.trim_start_matches('='))?, u64::MAX));
    }
    if let Some(v) = text.strip_prefix('<') {
        return Some((0, bytes(v.trim_start_matches('='))?));
    }
    if let Some((from, to)) = text.split_once("..") {
        let (from, to) = (bytes(from)?, bytes(to)?);
        return Some((from.min(to), from.max(to)));
    }
    let n = bytes(text)?;
    Some((n - n / 20, n + n / 20))
}

/// The first and the last day of "2026", "2026-12" or "2026-12-29".
fn span(text: &str) -> Option<(i64, i64)> {
    let mut parts = text.split('-').map(|p| p.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next(), parts.next());
    if !(1970..=2200).contains(&year) || parts.next().is_some() {
        return None;
    }
    let first = |y: i64, m: i64| day_number(y, m, 1);
    let next = |y: i64, m: i64| if m == 12 { first(y + 1, 1) } else { first(y, m + 1) };
    match (month, day) {
        (None, _) => Some((first(year, 1), first(year + 1, 1) - 1)),
        (Some(m), None) => m.filter(|m| (1..=12).contains(m)).map(|m| (first(year, m), next(year, m) - 1)),
        (Some(m), Some(d)) => {
            let m = m.filter(|m| (1..=12).contains(m))?;
            let day = first(year, m) + d.filter(|d| *d >= 1)? - 1;
            (day < next(year, m)).then_some((day, day))
        }
    }
}

/// The day since 1970. (Howard Hinnant's days_from_civil, public domain.)
pub fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn days(text: &str, today: i64) -> Option<(i64, i64)> {
    // A file from tomorrow is from a clock that is wrong; it is new all the same.
    const END: i64 = i64::MAX;
    let this_year = || (0..=366).map(|back| today - back).find(|d| (1970..=2200).any(|y| day_number(y, 1, 1) == *d));
    Some(match text {
        "today" | "сегодня" => (today, END),
        "yesterday" | "вчера" => (today - 1, today - 1),
        "week" | "неделя" => (today - 6, END),
        "month" | "месяц" => (today - 29, END),
        "year" | "год" => (this_year()?, END),
        "old" | "давно" => (i64::MIN, today - 366),
        _ => {
            if let Some(v) = text.strip_prefix('>') {
                (span(v.trim_start_matches('='))?.0, END)
            } else if let Some(v) = text.strip_prefix('<') {
                (i64::MIN, span(v.trim_start_matches('='))?.0 - 1)
            } else if let Some((from, to)) = text.split_once("..") {
                (span(from)?.0, span(to)?.1)
            } else {
                span(text)?
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: i64 = 20_816; // 29 Dec 2026

    fn of(text: &str) -> Query {
        Query::read(text, TODAY)
    }

    fn file(size: u64, day: i64) -> Facts {
        Facts { is_dir: false, size, day }
    }

    #[test]
    fn words_stay_words_and_the_rest_is_what_a_file_has_to_be() {
        let q = of("Holiday type:Pictures size:>10mb 2026 date:week");
        assert_eq!(q.words, ["Holiday", "2026"]);
        assert_eq!((q.genre, q.size, q.days), (Some(Genre::Picture), Some((10 << 20, u64::MAX)), Some((TODAY - 6, i64::MAX))));
        assert!(q.is_picky() && !of("holiday").is_picky() && of("  ").is_empty() && !q.is_empty());
        assert!(q.takes("a.jpg", file(11 << 20, TODAY)));
        assert!(!q.takes("a.jpg", file(9 << 20, TODAY)) && !q.takes("a.jpg", file(11 << 20, TODAY - 7)) && !q.takes("a.pdf", file(11 << 20, TODAY)));
        assert!(!q.takes("a.jpg", Facts { is_dir: true, ..file(11 << 20, TODAY) }), "a folder has no size of its own");
    }

    #[test]
    fn it_can_be_asked_in_russian() {
        assert_eq!(of("Отпуск вид:Картинки размер:>10мб дата:неделя"), of("Отпуск type:pictures size:>10mb date:week"));
    }

    #[test]
    fn what_is_only_half_typed_says_nothing_yet() {
        for text in ["size:", "size:>", "size:>10x", "date:", "date:2026-13", "date:2026-02-30", "type:", "date:12"] {
            assert!(of(text).is_empty(), "{text}: {:?}", of(text));
        }
        assert_eq!(of("size:>1gb size:>").size, Some((1 << 30, u64::MAX)));
    }

    #[test]
    fn sizes_can_be_said_in_many_ways() {
        assert_eq!(of("size:<1.5GB").size, Some((0, (3u64 << 30) / 2)));
        assert_eq!(of("size:1gb..10mb").size, Some((10 << 20, 1 << 30)));
        assert_eq!(of("size:empty").size, Some((0, 0)));
        assert_eq!(of("size:100").size, Some((95, 105)));
        assert_eq!(of("size:>=2k").size, Some((2048, u64::MAX)));
    }

    #[test]
    fn days_can_be_said_in_many_ways() {
        let day = |y, m, d| day_number(y, m, d);
        assert_eq!((day(1970, 1, 1), day(2026, 12, 29), day(2024, 2, 29)), (0, TODAY, 19_782));
        assert_eq!(of("date:2026").days, Some((day(2026, 1, 1), day(2026, 12, 31))));
        assert_eq!(of("date:2024-02").days, Some((day(2024, 2, 1), day(2024, 2, 29))));
        assert_eq!(of("date:2026-12-05").days, Some((day(2026, 12, 5), day(2026, 12, 5))));
        assert_eq!(of("date:>2026-12").days, Some((day(2026, 12, 1), i64::MAX)));
        assert_eq!(of("date:<2026-12-05").days, Some((i64::MIN, day(2026, 12, 4))));
        assert_eq!(of("date:2025-12..2026-01").days, Some((day(2025, 12, 1), day(2026, 1, 31))));
        assert_eq!(of("date:year").days, Some((day(2026, 1, 1), i64::MAX)));
        assert_eq!(of("date:yesterday").days, Some((TODAY - 1, TODAY - 1)));
        assert!(of("date:today").takes("a", file(0, TODAY + 1)), "a clock that is wrong");
    }

    #[test]
    fn endings_are_typed_as_people_are_used_to() {
        for text in ["*.pdf", "type:pdf", "ext:.PDF", "type:*.pdf"] {
            assert!(of(text).takes("a.pdf", file(1, 0)) && !of(text).takes("pdf", file(1, 0)) && !of(text).takes("a.pdfx", file(1, 0)), "{text}");
        }
        let two = of("type:jpg,png");
        assert!(two.takes("a.png", file(1, 0)) && two.takes("a.jpg", file(1, 0)) && !two.takes("a.gif", file(1, 0)));
        let q = of("report*.docx");
        assert_eq!(q.words, ["report"]);
        assert!(q.takes("report 1.docx", file(1, 0)) && !q.takes("report.txt", file(1, 0)));
        assert_eq!((of("*holiday*").words, of("*.*").is_empty(), of("*").is_empty()), (vec!["holiday".to_string()], true, true));
        assert!(of("type:folders").takes("a.pdf", Facts { is_dir: true, ..file(0, 0) }) && !of("type:folders").takes("a", file(0, 0)));
    }

    #[test]
    fn a_button_writes_its_part_and_leaves_the_rest() {
        assert_eq!(with("my photo Size:>1gb x", SIZE, Some(">10mb")), "my photo x size:>10mb ");
        assert_eq!(with("size:>1gb", SIZE, None), "");
        assert_eq!(with("", TYPE, Some("pictures")), "type:pictures ");
        assert_eq!((value("a kind:music", TYPE), value("a", TYPE), value("size:>1 size:>2", SIZE)), (Some("music"), None, Some(">2")));
    }
}
