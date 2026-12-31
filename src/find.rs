//! Find and replace: a pattern (plain text or a regex), and a search that goes through a
//! large text a piece at a time so the window never waits for it.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use fancy_regex::{Captures, CompileError, Error, ParseError, Regex, RegexBuilder};

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Query {
    pub text: String,
    /// Capitals and small letters differ.
    pub case: bool,
    /// Whole words only.
    pub word: bool,
    pub regex: bool,
}

pub struct Finder {
    re: Regex,
    /// No match can go over a line end, so each piece of whole lines can be searched alone.
    by_lines: bool,
}

/// Can a match of `p` never hold a line end? Only for what is certain: anything unusual
/// says no, and the text is searched in one go.
fn stays_in_line(p: &str) -> bool {
    let mut c = p.chars().peekable();
    let mut class = false;
    while let Some(ch) = c.next() {
        match ch {
            '\n' | '\r' => return false,
            '\\' => match c.next() {
                Some('w' | 'd' | 'b' | 'B' | 't') => {}
                // Back-references, and signs that stand for themselves.
                Some(e) if e.is_ascii_digit() && e != '0' || e.is_ascii_punctuation() && !matches!(e, '<' | '>') => {}
                _ => return false,
            },
            '[' if !class => {
                class = true;
                if c.peek() == Some(&'^') {
                    return false;
                }
                if c.peek() == Some(&']') {
                    c.next();
                }
            }
            // A set inside a set, a range from a control letter to a sign, [:space:]...
            '[' if class => return false,
            ']' if class => class = false,
            '-' if class => {}
            c if class && c < ' ' => return false,
            '(' if !class && c.peek() == Some(&'?') => {
                c.next();
                match c.next() {
                    Some(':' | '=' | '!' | '>') => {}
                    // Look-behind, or a name.
                    Some('<') | Some('P') => {}
                    // Flags ((?s) lets a dot match a line end).
                    _ => return false,
                }
            }
            _ => {}
        }
    }
    true
}

fn say(e: Error) -> String {
    match e {
        Error::ParseError(at, e) => {
            let what = match e {
                ParseError::UnclosedOpenParen => "A \"(\" is never closed".into(),
                ParseError::InvalidRepeat | ParseError::TargetNotRepeatable => "There is nothing to repeat before *, +, ? or {".into(),
                ParseError::TrailingBackslash => "The \\ at the end needs a character after it".into(),
                ParseError::InvalidClass => "A \"[\" is never closed".into(),
                ParseError::InvalidEscape(s) => format!("{s} doesn't mean anything"),
                ParseError::InvalidBackref => "It refers to a group that isn't there".into(),
                e => format!("{e}"),
            };
            format!("{what} (at character {})", at + 1)
        }
        Error::CompileError(e) => match *e {
            CompileError::InvalidBackref(n) => format!("There is no group {n}"),
            CompileError::InnerError(_) | CompileError::PatternTooComplex => "The pattern is too large, or a part of it isn't right".into(),
            e => format!("{e}"),
        },
        _ => "The pattern isn't right".into(),
    }
}

fn wordy(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

impl Finder {
    /// Err: what is wrong with the pattern.
    pub fn new(q: &Query) -> Result<Finder, String> {
        // A mistake is told by its place in what was typed, not in what is added below.
        let build = |p: &str| RegexBuilder::new(p).case_insensitive(!q.case).multi_line(true).crlf(true).build().map_err(say);
        let mut p = if q.regex { q.text.clone() } else { fancy_regex::escape(&q.text).into_owned() };
        if q.regex {
            build(&p)?;
        }
        if q.word {
            // (A sign at an end has no word edge there.)
            let (a, b) = if q.regex { (true, true) } else { (wordy(q.text.chars().next()), wordy(q.text.chars().next_back())) };
            p = format!("{}(?:{p}){}", if a { r"\b" } else { "" }, if b { r"\b" } else { "" });
        }
        let by_lines = if q.regex { stays_in_line(&q.text) } else { !q.text.contains(['\n', '\r']) };
        Ok(Finder { re: build(&p)?, by_lines })
    }

    pub fn groups(&self) -> usize {
        self.re.captures_len()
    }

    /// What replaces the match `hit` of `text`. `range`: what was searched.
    pub fn replacement(&self, text: &str, range: Range<usize>, hit: Range<usize>, with: &Template) -> String {
        if let Some(t) = with.plain() {
            return String::from(t);
        }
        // Around the match, enough for what the pattern may look at.
        let part = if self.by_lines { lines_around(text, &range, &hit) } else { range };
        let start = hit.start - part.start;
        match self.re.captures_from_pos(&text[part], start) {
            Ok(Some(c)) => with.fill(&c),
            _ => String::from(&text[hit]),
        }
    }

    /// What would replace the match `hit` of `line`. None: more of the text is needed to say.
    pub fn preview(&self, line: &str, hit: Range<usize>, with: &Template) -> Option<String> {
        if let Some(t) = with.plain() {
            return Some(String::from(t));
        }
        if hit.end > line.len() {
            return None;
        }
        let c = self.re.captures_from_pos(line, hit.start).ok()??;
        c.get(0).is_some_and(|m| m.range() == hit).then(|| with.fill(&c))
    }

    /// `text` with every one of `hits` replaced.
    pub fn replace(&self, text: &str, range: Range<usize>, hits: &[(u32, u32)], with: &Template) -> String {
        let mut out = String::with_capacity(text.len() + hits.len() * 8);
        let mut from = 0;
        for &(a, b) in hits {
            let (a, b) = (a as usize, b as usize);
            out.push_str(&text[from..a]);
            match with.plain() {
                Some(t) => out.push_str(t),
                None => out.push_str(&self.replacement(text, range.clone(), a..b, with)),
            }
            from = b;
        }
        out.push_str(&text[from..]);
        out
    }
}

/// The whole lines `hit` is in, inside `range`.
fn lines_around(text: &str, range: &Range<usize>, hit: &Range<usize>) -> Range<usize> {
    let a = text[range.start..hit.start].rfind('\n').map_or(range.start, |i| range.start + i + 1);
    let b = text[hit.end..range.end].find('\n').map_or(range.end, |i| hit.end + i);
    a..b
}

enum Part {
    Text(String),
    Group(usize),
    Name(String),
}

/// The replacement: `$1` or `\1` a group, `$name` in `${name}`, `$0` or `$&` all of the
/// match, `\n` and `\t`, `$$` a dollar.
pub struct Template {
    parts: Vec<Part>,
}

impl Template {
    pub fn new(t: &str, regex: bool) -> Template {
        let mut parts: Vec<Part> = Vec::new();
        let mut text = String::new();
        let mut rest = t;
        while regex && let Some(i) = rest.find(['$', '\\']) {
            text.push_str(&rest[..i]);
            let sign = rest.as_bytes()[i];
            let after = &rest[i + 1..];
            let digits = after.bytes().take(2).take_while(u8::is_ascii_digit).count();
            let mut group = |p: Part, n: usize| {
                if !text.is_empty() {
                    parts.push(Part::Text(core::mem::take(&mut text)));
                }
                parts.push(p);
                n
            };
            let used = if digits > 0 {
                group(Part::Group(after[..digits].parse().unwrap_or(0)), digits)
            } else if sign == b'$' && after.starts_with('&') {
                group(Part::Group(0), 1)
            } else if sign == b'$' && after.starts_with('{') && let Some(end) = after.find('}') {
                let name = &after[1..end];
                group(name.parse().map_or_else(|_| Part::Name(String::from(name)), Part::Group), end + 1)
            } else {
                let (c, n) = match (sign, after.chars().next()) {
                    (b'\\', Some('n')) => ('\n', 1),
                    (b'\\', Some('t')) => ('\t', 1),
                    (b'\\', Some('\\')) => ('\\', 1),
                    (_, Some('$')) => ('$', 1),
                    _ => (sign as char, 0),
                };
                text.push(c);
                n
            };
            rest = &after[used..];
        }
        text.push_str(rest);
        if !text.is_empty() || parts.is_empty() {
            parts.push(Part::Text(text));
        }
        Template { parts }
    }

    /// It is the same for every match.
    fn plain(&self) -> Option<&str> {
        match self.parts.as_slice() {
            [Part::Text(t)] => Some(t),
            _ => None,
        }
    }

    /// A group the pattern doesn't have.
    pub fn missing(&self, f: &Finder) -> Option<String> {
        self.parts.iter().find_map(|p| match p {
            Part::Group(n) if *n >= f.groups() => Some(format!("${n}")),
            Part::Name(n) if !f.re.capture_names().flatten().any(|m| m == n) => Some(format!("${{{n}}}")),
            _ => None,
        })
    }

    fn fill(&self, c: &Captures<'_, str>) -> String {
        let mut out = String::new();
        for p in &self.parts {
            match p {
                Part::Text(t) => out.push_str(t),
                Part::Group(n) => out.push_str(c.get(*n).map_or("", |m| m.as_str())),
                Part::Name(n) => out.push_str(c.name(n).map_or("", |m| m.as_str())),
            }
        }
        out
    }
}

/// How much is searched in one go.
const PIECE: usize = 256 << 10;
/// This many lines that take too long, and the search gives up.
const STOPPED_MAX: usize = 40;

/// A search on its way through a text.
pub struct Search {
    /// The text searched, in one piece.
    pub text: String,
    pub range: Range<usize>,
    /// Matches so far, in order.
    pub hits: Vec<(u32, u32)>,
    at: usize,
    pub done: bool,
    /// Lines where the pattern took too long and was stopped.
    pub stopped: usize,
}

impl Search {
    pub fn new(text: String, range: Range<usize>) -> Search {
        Search { at: range.start, text, range, hits: Vec::new(), done: false, stopped: 0 }
    }

    /// Search the next piece.
    pub fn step(&mut self, f: &Finder) {
        if self.done {
            return;
        }
        let end = self.range.end;
        if !f.by_lines {
            self.stopped += !self.piece(f, self.at..end) as usize;
            self.done = true;
            return;
        }
        // Up to the last line end before the piece's end (or the next one, in a long line).
        let near = {
            let mut i = (self.at + PIECE).min(end);
            while !self.text.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        let stop = if near == end {
            end
        } else {
            let before = self.text[self.at..near].rfind('\n').map(|i| self.at + i);
            before.or_else(|| self.text[near..end].find('\n').map(|i| near + i)).unwrap_or(end)
        };
        let had = self.hits.len();
        if !self.piece(f, self.at..stop) {
            // Too long for one go: line by line.
            self.hits.truncate(had);
            let mut from = self.at;
            while from <= stop && self.stopped < STOPPED_MAX {
                let to = self.text[from..stop].find('\n').map_or(stop, |i| from + i);
                self.stopped += !self.piece(f, from..to) as usize;
                from = to + 1;
            }
        }
        self.at = stop + 1;
        self.done = stop == end || self.stopped >= STOPPED_MAX;
    }

    /// False: it took too long.
    fn piece(&mut self, f: &Finder, r: Range<usize>) -> bool {
        for m in f.re.find_iter(&self.text[r.clone()]) {
            match m {
                Ok(m) => self.hits.push(((r.start + m.start()) as u32, (r.start + m.end()) as u32)),
                Err(_) => return false,
            }
        }
        true
    }

    /// The first match that starts at or after `at` (none: the first of all).
    pub fn after(&self, at: usize) -> Option<usize> {
        let i = self.hits.partition_point(|h| (h.0 as usize) < at);
        (!self.hits.is_empty()).then_some(if i < self.hits.len() { i } else { 0 })
    }

    /// The last match that starts before `at` (none: the last of all).
    pub fn before(&self, at: usize) -> Option<usize> {
        let i = self.hits.partition_point(|h| (h.0 as usize) < at);
        (!self.hits.is_empty()).then(|| if i > 0 { i - 1 } else { self.hits.len() - 1 })
    }

    /// The match that is exactly `r`.
    pub fn exactly(&self, r: Range<usize>) -> Option<usize> {
        self.hits.binary_search(&(r.start as u32, r.end as u32)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use alloc::vec;

    fn regex(p: &str) -> Query {
        Query { text: p.into(), regex: true, ..Default::default() }
    }

    fn search(q: &Query, t: &str) -> (Finder, Search) {
        let f = Finder::new(q).unwrap();
        let mut s = Search::new(t.into(), 0..t.len());
        while !s.done {
            s.step(&f);
        }
        (f, s)
    }

    fn found(q: &Query, t: &str) -> Vec<String> {
        search(q, t).1.hits.iter().map(|h| t[h.0 as usize..h.1 as usize].to_string()).collect()
    }

    fn replaced(p: &str, with: &str, t: &str) -> String {
        let (f, s) = search(&regex(p), t);
        f.replace(t, 0..t.len(), &s.hits, &Template::new(with, true))
    }

    #[test]
    fn plain_text() {
        let q = Query { text: "a.b".into(), ..Default::default() };
        assert_eq!(found(&q, "a.b axb A.B"), ["a.b", "A.B"]);
        assert_eq!(found(&Query { case: true, ..q.clone() }, "a.b A.B"), ["a.b"]);
        let q = Query { text: "cat".into(), word: true, ..Default::default() };
        assert_eq!(search(&q, "cat concat cat_ (cat)").1.hits, [(0, 3), (17, 20)]);
        // A sign at the end has no word edge to look for.
        let q = Query { text: "f(".into(), word: true, ..Default::default() };
        assert_eq!(search(&q, "f(x) if(y)").1.hits, [(0, 2)]);
        // `$1` is only a group in a regex.
        let (f, s) = search(&Query { text: "x".into(), ..Default::default() }, "axb");
        assert_eq!(f.replace("axb", 0..3, &s.hits, &Template::new(r"$1\n", false)), r"a$1\nb");
    }

    #[test]
    fn groups_in_the_replacement() {
        assert_eq!(replaced(r"(\d{4})-(\d\d)-(\d\d)", "$3/$2/$1", "on 2026-12-24 and 2025-01-02"), "on 24/12/2026 and 02/01/2025");
        assert_eq!(replaced(r"(?<k>\w+)=(\w+)", r"\2=${k}!$$\t$&", "a=b"), "b=a!$\ta=b");
        assert_eq!(replaced(r"(\w+)=\1", "same", "x=x y=z"), "same y=z");
        assert_eq!(replaced(r"(?<=\$)\d+(?!\d|%)", "N", "$12 $5% 7"), "$N $5% 7");
        assert_eq!(replaced("^", "> ", "a\nb\n"), "> a\n> b\n> ");
        assert_eq!(replaced("$", ";", "a\n\nb"), "a;\n;\nb;");
        assert_eq!(replaced(r"\n+", " ", "a\n\nb\nc"), "a b c");
        assert_eq!(replaced(r"(\w+)\n(\w+)", r"$2\n$1", "one\ntwo"), "two\none");
        assert_eq!(replaced("x*", "-", "axb"), "-a-b-");
        let f = Finder::new(&regex("(a)")).unwrap();
        assert_eq!(Template::new("$2", true).missing(&f).as_deref(), Some("$2"));
        assert!(Template::new("$1$0", true).missing(&f).is_none());
    }

    #[test]
    fn mistakes_are_explained() {
        let say = |p: &str| Finder::new(&regex(p)).err().unwrap();
        assert!(say("(ab").contains("never closed"), "{}", say("(ab"));
        assert!(say("[ab").contains("never closed"), "{}", say("[ab"));
        assert!(say("*a").contains("nothing to repeat"), "{}", say("*a"));
        assert!(say("a\\").contains("at the end"), "{}", say("a\\"));
        assert!(!say(r"(a)\2").is_empty());
    }

    #[test]
    fn pieces_give_the_same_as_one_go() {
        let line = "2026-12-24 07:15 wifi  signal=71 same=same  \n";
        let t = line.repeat(PIECE * 3 / line.len()) + "last wifi";
        for p in ["wifi", "^", "$", r"\d+", r"(\w+)=\1", "^2026.*$", r"\bsame\b", "x*", "[a-z]+$"] {
            let (f, s) = search(&regex(p), &t);
            assert!(f.by_lines, "{p}");
            let whole: Vec<(u32, u32)> = f.re.find_iter(t.as_str()).map_while(|m| m.ok()).map(|m| (m.start() as u32, m.end() as u32)).collect();
            if p != r"(\w+)=\1" {
                assert_eq!(s.hits.len(), whole.len(), "{p}");
            }
            assert!(s.hits.starts_with(&whole), "{p}");
            assert_eq!(s.stopped, 0, "{p}");
        }
        for p in [r"\s", "[^a]", "(?s).", r"\W", "a\nb", r"\x0a", r"\R", "[[:space:]]"] {
            assert!(!stays_in_line(p), "{p}");
        }
    }

    #[test]
    fn an_endless_pattern_is_stopped() {
        let t = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa!\n".repeat(100) + "ab";
        let (_, s) = search(&regex(r"(a*)*\1b"), &t);
        assert_eq!((s.stopped, s.done), (STOPPED_MAX, true));
    }

    #[test]
    fn next_and_previous_go_round() {
        let (_, s) = search(&regex("a"), "a b a");
        assert_eq!((s.after(0), s.after(1), s.after(5)), (Some(0), Some(1), Some(0)));
        assert_eq!((s.before(5), s.before(4), s.before(0)), (Some(1), Some(0), Some(1)));
        assert_eq!((s.exactly(4..5), s.exactly(4..4)), (Some(1), None));
        assert_eq!(search(&regex("q"), "a").1.after(0), None);
        assert_eq!(vec![(0, 1)], Search { hits: vec![(0, 1)], ..Search::new("a".into(), 0..1) }.hits);
    }

    /// `cargo test --release --target x86_64-unknown-linux-gnu speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn speed_on_a_large_log() {
        let mut t = String::new();
        let mut i = 0u32;
        while t.len() < 50 << 20 {
            t.push_str(&format!("2026-12-24 07:{:02}:{:02} wifi  signal={} error={}\n", i / 60 % 60, i % 60, i % 97, i % 5));
            i += 1;
        }
        for p in ["error=[1-9]", r"^(\d{4})-(\d\d)-(\d\d)", "wifi", r"(?<=signal=)\d+(?= )", r"(\w+)=\1", r"\s+$"] {
            let now = std::time::Instant::now();
            let f = Finder::new(&regex(p)).unwrap();
            let mut s = Search::new(t.clone(), 0..t.len());
            let mut worst = 0;
            while !s.done {
                let step = std::time::Instant::now();
                s.step(&f);
                worst = worst.max(step.elapsed().as_millis());
            }
            let all = now.elapsed();
            let now = std::time::Instant::now();
            let n = f.replace(&t, 0..t.len(), &s.hits, &Template::new("<$1>", true)).len();
            std::println!("{p}: {} matches in {all:?}, longest step {worst} ms, stopped {}; replaced in {:?} ({n})", s.hits.len(), s.stopped, now.elapsed());
        }
    }
}
