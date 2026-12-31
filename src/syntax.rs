//! Colours for code: what each part of a line is, by the language of the file.
//!
//! A line is looked at by itself, knowing only what the line before it left open (a comment
//! or text of several lines). What each line leaves open is kept, so only what is on the
//! screen, and what changed above it, is looked at.

use crate::doc::Doc;
use alloc::string::ToString;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Plain,
    Word,
    Text,
    Comment,
    /// A function, or the name of a value.
    Name,
    Number,
    /// An error in a log.
    Bad,
}

impl Ink {
    pub fn colour(self) -> u32 {
        match self {
            Ink::Plain => crate::view::TEXT,
            Ink::Word => 0xFF7AB2,
            Ink::Text => 0xFC9867,
            Ink::Comment => 0x7F8C98,
            Ink::Name => 0x6BDFFF,
            Ink::Number => 0xD9C97C,
            Ink::Bad => 0xFF6B70,
        }
    }
}

/// What a line leaves open for the next.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Open {
    #[default]
    Nothing,
    /// A comment, and how many are inside each other.
    Comment(u8),
    /// Text: which kind of the language's, and how many # end it.
    Text(u8, u8),
    /// A tag of XML, a block of code in Markdown.
    Part,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Style {
    Plain,
    Code,
    Markup,
    Markdown,
    Settings,
    Log,
}

/// Text in quotes.
struct Quote {
    mark: &'static str,
    /// Over several lines.
    lines: bool,
    /// A backslash takes the next letter with it.
    escape: bool,
}

const fn q(mark: &'static str, lines: bool, escape: bool) -> Quote {
    Quote { mark, lines, escape }
}

pub struct Lang {
    pub name: &'static str,
    ends: &'static [&'static str],
    style: Style,
    words: &'static str,
    /// true, null...
    values: &'static str,
    comment: &'static [&'static str],
    /// A comment of several lines, and whether one can be inside another.
    block: Option<(&'static str, &'static str, bool)>,
    /// (The longer mark first.)
    quotes: &'static [Quote],
    /// Letters that can stand right before a quote.
    before: &'static str,
    /// Capitals don't matter in words.
    any_case: bool,
    /// `name:` is the name of a value.
    names: bool,
    /// 'a is a name and 'a' a letter; r#"..."# is text. (Rust)
    rust: bool,
}

const CODE: Lang = Lang {
    name: "Plain text",
    ends: &[],
    style: Style::Code,
    words: "",
    values: "true false null",
    comment: &["//"],
    block: Some(("/*", "*/", false)),
    quotes: &[q("\"", false, true), q("'", false, true)],
    before: "",
    any_case: false,
    names: false,
    rust: false,
};
const NONE: Lang = Lang { style: Style::Plain, block: None, comment: &[], quotes: &[], ..CODE };
const HASH: Lang = Lang { comment: &["#"], block: None, ..CODE };

const JS_WORDS: &str = "async await break case catch class const continue debugger default delete do else export extends finally for from function get if import in instanceof let new of return set static super switch this throw try typeof var void while with yield";
const JS_QUOTES: &[Quote] = &[q("\"", false, true), q("'", false, true), q("`", true, true)];
const C_WORDS: &str = "auto bool break case char const continue default do double else enum extern float for goto if inline int long register restrict return short signed sizeof static struct switch typedef union unsigned void volatile while #include #define #undef #if #ifdef #ifndef #elif #else #endif #pragma #error";
const PYTHON_QUOTES: &[Quote] = &[q("\"\"\"", true, true), q("'''", true, true), q("\"", false, true), q("'", false, true)];
const SHELL_QUOTES: &[Quote] = &[q("\"", true, true), q("'", true, false), q("`", false, true)];

/// What stands after the = of a setting.
const VALUE: Lang = Lang { style: Style::Code, quotes: &[q("\"", false, true), q("'", false, false)], any_case: true, ..NONE };

static LANGS: [Lang; 27] = [
    NONE,
    Lang { name: "Python", ends: &["py", "pyw"], words: "and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return try while with yield", values: "True False None self", quotes: PYTHON_QUOTES, before: "rRbBfFuU", ..HASH },
    Lang { name: "Rust", ends: &["rs"], words: "as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return static struct super trait type unsafe use where while", values: "true false self Self None Some Ok Err", block: Some(("/*", "*/", true)), quotes: &[q("\"", true, true)], before: "bc", rust: true, ..CODE },
    Lang { name: "Java", ends: &["java", "gradle"], words: "abstract assert boolean break byte case catch char class const continue default do double else enum extends final finally float for if implements import instanceof int interface long native new package permits private protected public record return sealed short static strictfp super switch synchronized this throw throws transient try var void volatile while yield", quotes: &[q("\"\"\"", true, true), q("\"", false, true), q("'", false, true)], ..CODE },
    Lang { name: "Kotlin", ends: &["kt", "kts"], words: "abstract actual annotation as break by catch class companion const constructor continue crossinline data do else enum expect external final finally for fun get if import in infix init inline inner interface internal is lateinit noinline object open operator out override package private protected public reified return sealed set super suspend tailrec this throw try typealias val value var vararg when where while", block: Some(("/*", "*/", true)), quotes: &[q("\"\"\"", true, false), q("\"", false, true), q("'", false, true)], ..CODE },
    Lang { name: "C", ends: &["c", "h"], words: C_WORDS, values: "true false NULL", before: "LuU", ..CODE },
    Lang { name: "C++", ends: &["cpp", "hpp", "cc", "cxx"], words: "auto bool break case catch char class concept const constexpr continue decltype default delete do double else enum explicit export extern final float for friend goto if inline int long mutable namespace new noexcept operator override private protected public requires return short signed sizeof static static_cast struct switch template this throw try typedef typename union unsigned using virtual void volatile while #include #define #undef #if #ifdef #ifndef #elif #else #endif #pragma #error", values: "true false nullptr NULL", before: "LuUR", ..CODE },
    Lang { name: "C#", ends: &["cs"], words: "abstract as async await base bool break byte case catch char checked class const continue decimal default delegate do double else enum event explicit extern finally fixed float for foreach get if implicit in init int interface internal is lock long namespace new object operator out override params private protected public readonly record ref return sbyte sealed set short sizeof static string struct switch this throw try typeof uint ulong unchecked unsafe ushort using var virtual void volatile when where while yield #if #else #endif #region #endregion #nullable", quotes: &[q("\"\"\"", true, false), q("\"", false, true), q("'", false, true)], before: "$@", ..CODE },
    Lang { name: "JavaScript", ends: &["js", "mjs", "cjs", "jsx"], words: JS_WORDS, values: "true false null undefined NaN", quotes: JS_QUOTES, ..CODE },
    Lang { name: "TypeScript", ends: &["ts", "tsx"], words: "abstract any as async await boolean break case catch class const continue declare default delete do else enum export extends finally for from function get if implements import in instanceof interface is keyof let namespace never new number of private protected public readonly return satisfies set static string super switch this throw try type typeof unknown var void while yield", values: "true false null undefined NaN", quotes: JS_QUOTES, ..CODE },
    Lang { name: "Go", ends: &["go"], words: "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var", values: "true false nil iota", quotes: &[q("\"", false, true), q("'", false, true), q("`", true, false)], ..CODE },
    Lang { name: "PHP", ends: &["php"], words: "abstract and as break case catch class const continue declare default do echo else elseif extends final finally fn for foreach function global if implements include instanceof interface match namespace new or private protected public require require_once return static switch throw trait try use var while yield", comment: &["//", "#"], ..CODE },
    Lang { name: "Ruby", ends: &["rb"], words: "alias and begin break case class def do else elsif end ensure for if in module next not or redo require rescue retry return self super then undef unless until when while yield", values: "true false nil", ..HASH },
    Lang { name: "Lua", ends: &["lua"], words: "and break do else elseif end for function goto if in local not or repeat return then until while", values: "true false nil", comment: &["--"], block: Some(("--[[", "]]", false)), ..CODE },
    Lang { name: "JSON", ends: &["json"], names: true, quotes: &[q("\"", false, true)], ..CODE },
    Lang { name: "XML", ends: &["xml", "svg", "xaml"], style: Style::Markup, ..CODE },
    Lang { name: "HTML", ends: &["html", "htm"], style: Style::Markup, ..CODE },
    Lang { name: "CSS", ends: &["css", "scss"], names: true, words: "@media @import @keyframes @font-face @supports @layer !important", values: "", comment: &[], ..CODE },
    Lang { name: "Markdown", ends: &["md"], style: Style::Markdown, ..NONE },
    Lang { name: "Settings", ends: &["ini", "cfg", "conf", "inf", "toml", "properties", "reg"], style: Style::Settings, values: "true false yes no on off", comment: &["#", ";"], ..HASH },
    Lang { name: "YAML", ends: &["yml", "yaml"], style: Style::Settings, values: "true false yes no on off null", ..HASH },
    Lang { name: "Log", ends: &["log"], style: Style::Log, ..NONE },
    Lang { name: "CSV", ends: &["csv", "tsv"], ..NONE },
    Lang { name: "Script", ends: &["sh", "nsh", "bash"], words: "break case continue do done echo elif else esac exit export fi for function if in local read return set shift source then unset until while cd cp mv rm mkdir", values: "true false", quotes: SHELL_QUOTES, ..HASH },
    Lang { name: "Script", ends: &["bat", "cmd"], words: "call cd choice cls copy del do echo else endlocal equ errorlevel exist exit for goto if in mkdir move neq not off on pause popd pushd rd ren set setlocal shift start title type", values: "", comment: &["::", "rem ", "@rem "], block: None, quotes: &[q("\"", false, false)], any_case: true, ..CODE },
    Lang { name: "Script", ends: &["ps1", "psm1"], words: "begin break catch class continue do else elseif end exit filter finally for foreach function if in param process return switch throw trap try until using while", values: "$true $false $null", comment: &["#"], block: Some(("<#", "#>", false)), quotes: &[q("\"", true, false), q("'", true, false)], any_case: true, ..CODE },
    Lang { name: "SQL", ends: &["sql"], words: "add all alter and as asc begin between by case check column commit constraint create cross database default delete desc distinct drop else end exists foreign from full grant group having if in index inner insert into is join key left like limit not on or order outer primary references right rollback select set table then trigger union unique update values view when where with int integer varchar text date timestamp boolean decimal", values: "true false null", comment: &["--"], quotes: &[q("'", true, false), q("\"", false, false)], any_case: true, ..CODE },
];

/// Sentences rather than code?
pub fn is_prose(l: &Lang) -> bool {
    matches!(l.name, "Plain text" | "Markdown")
}

impl Lang {
    /// `a.py` is Python.
    pub fn of(name: &str) -> &'static Lang {
        let ext = name.rsplit_once('.').map_or("", |n| n.1).to_ascii_lowercase();
        LANGS.iter().find(|l| l.ends.contains(&ext.as_str())).unwrap_or(&LANGS[0])
    }

    /// Can a line leave something open?
    fn carries(&self) -> bool {
        self.block.is_some() || matches!(self.style, Style::Markup | Style::Markdown) || self.quotes.iter().any(|q| q.lines) && self.style == Style::Code
    }

    fn listed(&self, list: &str, word: &str) -> bool {
        list.split(' ').any(|w| if self.any_case { w.eq_ignore_ascii_case(word) } else { w == word })
    }
}

/// Parts of a line: where each ends (from the line's start), and its colour.
pub type Parts = Vec<(usize, Ink)>;

/// Longer lines are plain from here on: nobody reads those by their colours.
const LINE_MAX: usize = 20_000;

struct Pen<'a> {
    t: &'a str,
    b: &'a [u8],
    at: usize,
    /// None: only what the line leaves open is asked for.
    out: Option<&'a mut Parts>,
}

impl Pen<'_> {
    fn to(&mut self, end: usize, ink: Ink) {
        if end > self.at
            && let Some(o) = &mut self.out
        {
            match o.last_mut() {
                Some(l) if l.1 == ink => l.0 = end,
                _ => o.push((end, ink)),
            }
        }
        self.at = self.at.max(end);
    }

    fn rest(&self) -> &str {
        &self.t[self.at..]
    }

    fn end(&self) -> usize {
        self.b.len()
    }

    /// As far as `f` holds, from `i` on.
    fn while_(&self, i: usize, f: impl Fn(u8) -> bool) -> usize {
        i + self.b[i..].iter().take_while(|b| f(**b)).count()
    }

    /// On in text that ends with `mark`, from `i` on. True: it ended.
    fn quoted(&mut self, i: usize, mark: &str, escape: bool) -> bool {
        let mut i = i;
        while i < self.b.len() {
            if escape && self.b[i] == b'\\' {
                i += 2;
            } else if self.b[i..].starts_with(mark.as_bytes()) {
                self.to(i + mark.len(), Ink::Text);
                return true;
            } else {
                i += 1;
            }
        }
        self.to(self.b.len(), Ink::Text);
        false
    }
}

fn letter(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// The parts of `line` (without its line end), which comes after one that left `open`.
/// Returns what this one leaves open.
pub fn scan(lang: &Lang, line: &str, open: Open, out: Option<&mut Parts>) -> Open {
    let mut cut = line.len().min(LINE_MAX);
    while !line.is_char_boundary(cut) {
        cut -= 1;
    }
    let line = &line[..cut];
    let mut p = Pen { t: line, b: line.as_bytes(), at: 0, out };
    match lang.style {
        Style::Plain => Open::Nothing,
        Style::Code => code(lang, &mut p, open),
        Style::Markup => markup(&mut p, open),
        Style::Markdown => markdown(&mut p, open),
        Style::Settings => {
            settings(lang, &mut p);
            Open::Nothing
        }
        Style::Log => {
            log(&mut p);
            Open::Nothing
        }
    }
}

fn code(lang: &Lang, p: &mut Pen, open: Open) -> Open {
    let mut open = open;
    while p.at < p.end() {
        match open {
            Open::Comment(n) => {
                let Some((start, end, nested)) = lang.block else { return Open::Nothing };
                let close = p.rest().find(end);
                let inner = p.rest().find(start).filter(|_| nested);
                match (inner, close) {
                    (Some(i), c) if c.is_none_or(|c| i < c) => {
                        p.to(p.at + i + start.len(), Ink::Comment);
                        open = Open::Comment(n.saturating_add(1));
                    }
                    (_, Some(c)) => {
                        p.to(p.at + c + end.len(), Ink::Comment);
                        open = if n > 1 { Open::Comment(n - 1) } else { Open::Nothing };
                    }
                    _ => p.to(p.end(), Ink::Comment),
                }
                continue;
            }
            Open::Text(k, signs) => {
                let Some(q) = lang.quotes.get(k as usize) else { return Open::Nothing };
                let ended = if signs > 0 { p.quoted(p.at, &("\"".to_string() + &"#".repeat(signs as usize - 1)), false) } else { p.quoted(p.at, q.mark, q.escape) };
                if ended {
                    open = Open::Nothing;
                }
                continue;
            }
            _ => {}
        }
        let (i, b) = (p.at, p.b[p.at]);
        let gap = i == 0 || !letter(p.b[i - 1]);
        // (`--[[` begins a comment of several lines, `--` one of one.)
        if lang.block.is_some_and(|b| p.rest().starts_with(b.0)) {
            p.to(i + lang.block.map_or(0, |b| b.0.len()), Ink::Comment);
            open = Open::Comment(1);
            continue;
        }
        let starts = |c: &&&str| p.b[i..].len() >= c.len() && p.b[i..i + c.len()].eq_ignore_ascii_case(c.as_bytes());
        if let Some(c) = lang.comment.iter().find(starts)
            // In a script, $# and a#b are no comments.
            && (!c.starts_with('#') || i == 0 || p.b[i - 1].is_ascii_whitespace() || !matches!(p.b[i - 1], b'$' | b'{') && lang.name != "Script")
            && (!c.ends_with(' ') || gap)
        {
            p.to(p.end(), Ink::Comment);
            break;
        }
        if b.is_ascii_whitespace() {
            p.to(i + 1, Ink::Plain);
            continue;
        }
        // Text, with the letters that belong to its start.
        let lead = if gap { p.while_(i, |b| lang.before.as_bytes().contains(&b)).min(i + 2) } else { i };
        if lang.rust {
            let raw = p.while_(i, |b| matches!(b, b'b' | b'c')).min(i + 1);
            if gap && p.b.get(raw) == Some(&b'r') {
                let signs = p.while_(raw + 1, |b| b == b'#');
                if p.b.get(signs) == Some(&b'"') {
                    p.to(signs + 1, Ink::Text);
                    open = Open::Text(0, (signs - raw).min(255) as u8);
                    continue;
                }
            }
            let tick = if p.b.get(lead) == Some(&b'\'') { lead } else { i };
            if p.b[tick] == b'\'' {
                let c = p.t[tick + 1..].chars().next();
                let after = tick + 1 + c.map_or(0, char::len_utf8);
                if c == Some('\\') || p.b.get(after) == Some(&b'\'') {
                    p.quoted(tick + 1, "'", true);
                } else {
                    p.to(p.while_(tick + 1, letter), Ink::Number);
                }
                continue;
            }
        }
        let quote = |at: usize| lang.quotes.iter().position(|q| p.b[at..].starts_with(q.mark.as_bytes()));
        if let Some((k, at)) = quote(lead).map(|k| (k, lead)).or_else(|| quote(i).map(|k| (k, i))) {
            let q = &lang.quotes[k];
            let from = p.at;
            let ended = p.quoted(at + q.mark.len(), q.mark, q.escape);
            if lang.names && ended && p.t[p.at..].trim_start().starts_with(':') {
                // "name": (JSON)
                let end = p.at;
                if let Some(o) = &mut p.out {
                    o.pop();
                }
                p.at = from;
                p.to(end, Ink::Name);
            }
            if !ended && q.lines {
                open = Open::Text(k as u8, 0);
            }
            continue;
        }
        if b.is_ascii_digit() && gap {
            let mut e = i;
            while e < p.end() && (letter(p.b[e]) || p.b[e] == b'.' && p.b.get(e + 1).is_some_and(u8::is_ascii_digit) || matches!(p.b[e], b'+' | b'-') && matches!(p.b[e - 1], b'e' | b'E') && !p.b[i..].starts_with(b"0x")) {
                e += 1;
            }
            p.to(e, Ink::Number);
            continue;
        }
        let sign = matches!(b, b'#' | b'@' | b'$' | b'!');
        if letter(b) || sign {
            let dash = lang.name == "CSS";
            let e = p.while_(i + 1, |b| letter(b) || dash && b == b'-');
            if p.out.is_none() {
                p.at = e;
                continue;
            }
            let word = &p.t[i..e];
            let next = p.b.get(e);
            let call = next == Some(&b'(') || lang.rust && next == Some(&b'!') && p.b.get(e + 1) != Some(&b'=');
            let ink = match b {
                _ if lang.listed(lang.words, word) => Ink::Word,
                _ if lang.listed(lang.values, word) => Ink::Number,
                b'@' if e > i + 1 && gap => Ink::Name,
                b'#' if dash => Ink::Number,
                _ if letter(b) && (call || lang.names && p.t[e..].trim_start().starts_with(':')) => Ink::Name,
                _ => Ink::Plain,
            };
            // (A sign that begins no word of the language is one by itself.)
            p.to(if ink == Ink::Plain && sign { i + 1 } else { e }, ink);
            continue;
        }
        p.to(i + 1, Ink::Plain);
    }
    // An empty line leaves open what was.
    open
}

fn markup(p: &mut Pen, open: Open) -> Open {
    let mut open = open;
    while p.at < p.end() {
        let i = p.at;
        match open {
            Open::Comment(_) => match p.rest().find("-->") {
                Some(e) => {
                    p.to(i + e + 3, Ink::Comment);
                    open = Open::Nothing;
                }
                None => p.to(p.end(), Ink::Comment),
            },
            Open::Part => match p.b[i] {
                b'>' => {
                    p.to(i + 1, Ink::Word);
                    open = Open::Nothing;
                }
                b'/' | b'?' => p.to(i + 1, Ink::Word),
                m @ (b'"' | b'\'') => {
                    p.quoted(i + 1, if m == b'"' { "\"" } else { "'" }, false);
                }
                b if letter(b) => p.to(p.while_(i, |b| letter(b) || matches!(b, b'-' | b':' | b'.')), Ink::Name),
                _ => p.to(i + 1, Ink::Plain),
            },
            _ => {
                if p.rest().starts_with("<!--") {
                    p.to(i + 4, Ink::Comment);
                    open = Open::Comment(1);
                } else if p.b[i] == b'<' && p.b.get(i + 1).is_some_and(|b| letter(*b) || matches!(b, b'/' | b'?' | b'!')) {
                    p.to(p.while_(i + 2, |b| letter(b) || matches!(b, b'-' | b':' | b'.')), Ink::Word);
                    open = Open::Part;
                } else if p.b[i] == b'&' && p.rest().find(';').is_some_and(|e| e < 10) {
                    p.to(i + p.rest().find(';').unwrap_or(0) + 1, Ink::Number);
                } else {
                    p.to(p.while_(i + 1, |b| !matches!(b, b'<' | b'&')), Ink::Plain);
                }
            }
        }
    }
    open
}

fn markdown(p: &mut Pen, open: Open) -> Open {
    let t = p.t.trim_start();
    let fence = t.starts_with("```") || t.starts_with("~~~");
    if open == Open::Part || fence {
        p.to(p.end(), Ink::Text);
        return if fence != (open == Open::Part) { Open::Part } else { Open::Nothing };
    }
    let signs = p.while_(0, |b| b == b'#');
    if signs > 0 && matches!(p.b.get(signs), None | Some(b' ')) {
        p.to(p.end(), Ink::Word);
        return Open::Nothing;
    }
    if t.starts_with('>') {
        p.to(p.end(), Ink::Comment);
        return Open::Nothing;
    }
    // The sign or number of a list.
    let from = p.end() - t.len();
    let digits = p.while_(from, |b| b.is_ascii_digit());
    let mark = if digits > from { digits } else { from };
    if p.b.get(mark).is_some_and(|b| if digits > from { *b == b'.' } else { matches!(b, b'-' | b'*' | b'+') }) && p.b.get(mark + 1) == Some(&b' ') {
        p.to(from, Ink::Plain);
        p.to(mark + 1, Ink::Number);
    }
    while p.at < p.end() {
        let i = p.at;
        match p.b[i] {
            b'`' if p.t[i + 1..].contains('`') => {
                p.quoted(i + 1, "`", false);
            }
            b'[' => match (p.rest().find("]("), p.rest().find(')')) {
                (Some(m), Some(e)) if m < e => {
                    p.to(i + m + 1, Ink::Name);
                    p.to(i + e + 1, Ink::Comment);
                }
                _ => p.to(i + 1, Ink::Plain),
            },
            _ => p.to(p.while_(i + 1, |b| !matches!(b, b'`' | b'[')), Ink::Plain),
        }
    }
    Open::Nothing
}

fn settings(lang: &Lang, p: &mut Pen) {
    let t = p.t.trim_start();
    let from = p.end() - t.len();
    p.to(from, Ink::Plain);
    if lang.comment.iter().any(|c| t.starts_with(c)) {
        return p.to(p.end(), Ink::Comment);
    }
    if t.starts_with('[') {
        let e = p.t.rfind(']').map_or(p.end(), |e| e + 1);
        p.to(e, Ink::Word);
    } else {
        let yaml = lang.name == "YAML";
        if yaml && t.starts_with("- ") {
            p.to(from + 2, Ink::Number);
        }
        let e = p.b[p.at..].iter().position(|b| *b == b':' || *b == b'=' && !yaml);
        if let Some(e) = e.map(|e| p.at + e).filter(|e| !yaml || matches!(p.b.get(e + 1), None | Some(b' '))) {
            p.to(e, Ink::Name);
            p.to(e + 1, Ink::Plain);
        }
    }
    // The value: text in quotes, numbers, yes and no; a comment only after a gap.
    let value = Lang { values: lang.values, ..VALUE };
    let note = (p.at..p.end()).find(|&i| i > 0 && p.b[i - 1].is_ascii_whitespace() && lang.comment.iter().any(|c| p.b[i..].starts_with(c.as_bytes())));
    // (Not one inside quotes.)
    let note = note.filter(|&i| p.b[p.at..i].iter().filter(|b| **b == b'"').count() % 2 == 0);
    let end = note.unwrap_or(p.end());
    let mut part = Pen { t: &p.t[..end], b: &p.b[..end], at: p.at, out: p.out.as_deref_mut() };
    code(&value, &mut part, Open::Nothing);
    p.at = end;
    p.to(p.end(), Ink::Comment);
}

fn log(p: &mut Pen) {
    // The time at the start.
    if p.b.first().is_some_and(|b| b.is_ascii_digit() || *b == b'[') {
        let e = p.while_(0, |b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'.' | b',' | b'/' | b'T' | b'Z' | b'+' | b' ' | b'[' | b']'));
        // (Not the number after it.)
        let e = if e < p.end() { p.t[..e].rfind([' ', ']']).map_or(0, |i| i + 1) } else { e };
        p.to(e, Ink::Comment);
    }
    while p.at < p.end() {
        let i = p.at;
        let e = p.while_(i, |b| b.is_ascii_alphabetic());
        if e > i {
            let is = |list: &[&str]| list.iter().any(|w| w.eq_ignore_ascii_case(&p.t[i..e]));
            let ink = if is(&["error", "err", "errors", "fatal", "panic", "critical", "fail", "failed", "failure", "exception"]) {
                Ink::Bad
            } else if is(&["warn", "warning", "warnings"]) {
                Ink::Number
            } else {
                Ink::Plain
            };
            p.to(e, ink);
        } else if p.b[i] == b'"' && p.t[i + 1..].contains('"') {
            p.quoted(i + 1, "\"", false);
        } else {
            p.to(p.while_(i + 1, |b| !b.is_ascii_alphabetic() && b != b'"'), Ink::Plain);
        }
    }
}

/// The colours of one text.
pub struct Code {
    pub lang: &'static Lang,
    /// What is open at the start of each line looked at so far.
    open: Vec<Open>,
}

impl Code {
    pub fn new(name: &str) -> Code {
        Code { lang: Lang::of(name), open: Vec::new() }
    }

    /// Know what is open as far as line `upto`; about `most` bytes in one go. False: there is
    /// more to look at.
    pub fn ready(&mut self, doc: &mut Doc, upto: usize, most: usize) -> bool {
        let changed = doc.take_changed();
        if !self.lang.carries() {
            return true;
        }
        self.open.truncate(changed.saturating_add(1));
        if self.open.is_empty() {
            self.open.push(Open::Nothing);
        }
        let upto = upto.min(doc.lines() - 1);
        let mut left = most;
        while self.open.len() <= upto {
            let line = self.open.len() - 1;
            let t = doc.head(line, LINE_MAX);
            let open = scan(self.lang, &t, self.open[line], None);
            self.open.push(open);
            left = left.saturating_sub(t.len() + 16);
            if left == 0 {
                return self.open.len() > upto;
            }
        }
        true
    }

    /// What is open at the start of `line`, as far as that is known.
    pub fn open_at(&self, line: usize) -> Open {
        self.open.get(line).copied().unwrap_or_default()
    }

    /// The parts of `line`, and what it leaves open.
    pub fn parts(&self, doc: &Doc, line: usize, open: Open) -> (Parts, Open) {
        let mut out = Vec::new();
        if self.lang.style == Style::Plain {
            return (out, Open::Nothing);
        }
        let open = scan(self.lang, &doc.head(line, LINE_MAX), open, Some(&mut out));
        (out, open)
    }

    /// The bracket at the caret and the one that belongs to it, looking through `most` bytes.
    /// Brackets in text and comments only go with others there.
    pub fn pair(&self, doc: &Doc, most: usize) -> Option<(usize, usize)> {
        const ALL: &str = "([{)]}";
        let at = doc.at();
        let line = doc.line_of(at);
        let near = |r: core::ops::Range<usize>| doc.text().byte_slice(r);
        let after = near(at..doc.line_end(line)).chars().next().filter(|c| ALL.contains(*c)).map(|c| (at, c));
        let before = || near(doc.line_start(line)..at.min(doc.line_end(line))).chars().next_back().filter(|c| ALL.contains(*c)).map(|c| (at - 1, c));
        let (here, c) = after.or_else(before)?;
        let k = ALL.find(c)?;
        let (forward, other) = (k < 3, ALL.as_bytes()[(k + 3) % 6]);
        // Is what is at `i` of a line in text or a comment?
        let aside = |parts: &Parts, i: usize| {
            let n = parts.partition_point(|p| p.0 <= i);
            parts.get(n).is_some_and(|p| matches!(p.1, Ink::Text | Ink::Comment))
        };
        let start = doc.line_start(line);
        let (parts, mut open) = self.parts(doc, line, self.open_at(line));
        let kind = aside(&parts, here - start);
        let (mut deep, mut left) = (0, most);
        let (mut line, mut parts, mut start) = (line, parts, start);
        loop {
            let t = doc.part(start..doc.line_end(line));
            let mut look = |i: usize, b: u8| {
                let i = start + i;
                if (b != c as u8 && b != other) || (forward && i < here) || (!forward && i > here) || aside(&parts, i - start) != kind {
                    return false;
                }
                if b == c as u8 { deep += 1 } else { deep -= 1 }
                deep == 0
            };
            let found = if forward { t.bytes().enumerate().find(|&(i, b)| look(i, b)) } else { t.bytes().enumerate().rev().find(|&(i, b)| look(i, b)) };
            if let Some((i, _)) = found {
                return Some((here, start + i));
            }
            left = left.saturating_sub(t.len() + 16);
            if left == 0 || line == 0 && !forward || line + 1 >= doc.lines() && forward {
                return None;
            }
            line = if forward { line + 1 } else { line - 1 };
            start = doc.line_start(line);
            (parts, open) = self.parts(doc, line, if forward { open } else { self.open_at(line) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Coding, Ends};
    use std::string::String;
    use std::{format, vec};

    /// Each line with a letter for each colour: w t c n(ame) #(number) ! and a point for plain.
    fn inks(name: &str, text: &str) -> Vec<String> {
        let mut doc = Doc::new(text, Coding::Utf8, Ends::Unix);
        let mut code = Code::new(name);
        assert!(code.ready(&mut doc, usize::MAX, usize::MAX));
        (0..doc.lines())
            .map(|l| {
                let (parts, _) = code.parts(&doc, l, code.open_at(l));
                let (mut s, mut i) = (String::new(), 0);
                for (end, ink) in parts {
                    let c = match ink {
                        Ink::Plain => '.',
                        Ink::Word => 'w',
                        Ink::Text => 't',
                        Ink::Comment => 'c',
                        Ink::Name => 'n',
                        Ink::Number => '#',
                        Ink::Bad => '!',
                    };
                    (i..end).for_each(|_| s.push(c));
                    i = end;
                }
                s
            })
            .collect()
    }

    fn check(name: &str, lines: &[(&str, &str)]) {
        let text = lines.iter().map(|l| l.0).collect::<Vec<_>>().join("\n");
        for ((t, want), got) in lines.iter().zip(inks(name, &text)) {
            assert_eq!(&got, want, "{name}: {t}");
        }
    }

    #[test]
    fn python() {
        check(
            "a.py",
            &[
                ("def f(x):  # it's", "www.n......cccccc"),
                (r#"s = r"\d" + 'a\'b'"#, "....ttttt...tttttt"),
                ("if not 1.5e-3:", "ww.www.######."),
                ("\"\"\"Two", "tttttt"),
                ("lines\"\"\" + x1", "tttttttt....."),
                ("@cache", "nnnnnn"),
                ("a@b == None", ".......####"),
                ("name# c", "....ccc"),
                ("x = 'open", "....ttttt"),
                ("y = 2", "....#"),
            ],
        );
    }

    #[test]
    fn rust_and_kotlin() {
        check(
            "a.rs",
            &[
                ("fn a<'b>(c: &'b str) {", "ww...##......##......."),
                ("let c = 'x'; '\\''", "www.....ttt..tttt"),
                ("b\"x\" br#\"a\"b\"# r", "tttt.ttttttttt.."),
                ("/* one /* two */", "cccccccccccccccc"),
                ("still */ vec![1]", "cccccccc.nnn..#."),
                ("r##\"open \"#", "ttttttttttt"),
                ("shut\"## a != b", "ttttttt......."),
            ],
        );
        check("a.kt", &[("val a = \"\"\"x", "www.....tttt"), ("\\\"\"\"; fun f() = 0xFFu", "tttt..www.n.....#####")]);
        check("a.h", &[("#include <a.h> // x", "wwwwwwww.......cccc"), ("a # b", ".....")]);
    }

    #[test]
    fn the_others() {
        check("a.json", &[("{\"a\": \"b\", \"c\" : [1, true]}", ".nnn..ttt..nnn....#..####..")]);
        check("a.html", &[("<a href=\"x\">b &amp; c</a>", "ww.nnnn.tttw..#####..wwww"), ("<!-- one", "cccccccc"), ("two --> <p", "ccccccc.ww"), ("id=x>y", "nn.nw.")]);
        check("a.md", &[("# Top", "wwwww"), ("- a `b` [c](d)", "#...ttt.nnnccc"), ("```py", "ttttt"), ("# code", "tttttt"), ("```", "ttt"), ("12. x", "###..")]);
        check("a.ini", &[("[rules] ; x", "wwwwwww.ccc"), ("allow = 12 # y", "nnnnnn..##.ccc"), ("; note", "cccccc"), ("a=\"b # c\"", "n.ttttttt")]);
        check("a.yml", &[("- name: yes", "##nnnn..###"), ("url: http://a:1", "nnn...........#")]);
        check("a.log", &[("2026-12-24 07:15 wifi ERROR 14", "ccccccccccccccccc.....!!!!!..."), ("warning \"x\"", "#######.ttt"), ("12 apples", "ccc......")]);
        check("a.sh", &[("if [ $# -gt 1 ]; then # x", "ww..........#....wwww.ccc")]);
        check("a.bat", &[("REM x", "ccccc"), ("Echo premium 1", "wwww.........#")]);
        check("a.css", &[("a { color: #ff00aa; }", "....nnnnn..#######..."), ("/* x", "cccc"), ("*/ b", "cc..")]);
        check("a.sql", &[("SELECT 'a' -- b", "wwwwww.ttt.cccc")]);
        check("a.lua", &[("x = 1 --[[ a", "....#.cccccc"), ("b ]] end", "cccc.www")]);
        assert_eq!(inks("a.txt", "def"), [""]);
        assert_eq!((Lang::of("X.PY").name, Lang::of("none").name), ("Python", "Plain text"));
    }

    /// No text of any kind makes it stop, go back, or end before the line does.
    #[test]
    fn odd_text_does_no_harm() {
        let bits = ["'", "\"", "\"\"\"", "`", "\\", "#", "r#\"", "/*", "*/", "<", ">", "<!--", "-->", "[", "](", ")", "&", ";", "\u{e9}", "\u{1F600}", "a", "1", "e-", " ", "$", "@", "=", ":", "- ", "rem ", "{-", "--[["];
        let mut seed = 11u32;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize % n
        };
        for lang in &LANGS {
            let mut open = Open::Nothing;
            for _ in 0..3000 {
                let line: String = (0..roll(9)).map(|_| bits[roll(bits.len())]).collect();
                let mut parts = vec![];
                let next = scan(lang, &line, open, Some(&mut parts));
                assert_eq!(next, scan(lang, &line, open, None), "{} {line}", lang.name);
                assert!(parts.windows(2).all(|w| w[0].0 < w[1].0) && parts.iter().all(|p| line.is_char_boundary(p.0)), "{} {line} {parts:?}", lang.name);
                assert_eq!(parts.last().map_or(0, |p| p.0), if lang.style == Style::Plain { 0 } else { line.len() }, "{} {line}", lang.name);
                open = next;
            }
        }
    }

    #[test]
    fn only_what_changed_is_looked_at_again() {
        let text: String = (0..1000).map(|i| format!("x{i} = 1\n")).collect();
        let mut doc = Doc::new(&text, Coding::Utf8, Ends::Unix);
        let mut code = Code::new("a.py");
        while !code.ready(&mut doc, 900, 2000) {}
        assert!(code.open.len() > 900 && code.open.len() < 1000);
        doc.replace(0..0, "'''");
        assert!(!code.ready(&mut doc, 900, 2000));
        while !code.ready(&mut doc, 900, 2000) {}
        assert_eq!(code.open_at(900), Open::Text(1, 0));
        doc.undo(false);
        while !code.ready(&mut doc, 900, 2000) {}
        assert_eq!(code.open_at(900), Open::Nothing);
        // A change far down leaves what is above it alone.
        let at = doc.line_start(500);
        doc.replace(at..at, "y\n");
        assert_eq!((doc.take_changed(), doc.take_changed()), (500, usize::MAX));
    }

    #[test]
    fn brackets_go_in_pairs() {
        let pair = |name: &str, text: &str, at: usize| {
            let mut doc = Doc::new(text, Coding::Utf8, Ends::Unix);
            let mut code = Code::new(name);
            code.ready(&mut doc, usize::MAX, usize::MAX);
            doc.put(at, at);
            code.pair(&doc, 10_000)
        };
        let t = "f(a, [1,\n\")\", (2)\n]) # )";
        assert_eq!(pair("a.py", t, 1), Some((1, 19)));
        assert_eq!(pair("a.py", t, 20), Some((19, 1)));
        assert_eq!(pair("a.py", t, 5), Some((5, 18)));
        assert_eq!(pair("a.py", t, 18), Some((18, 5)));
        // The caret after a bracket will do; one with no other half has none.
        assert_eq!(pair("a.py", t, 2), Some((1, 19)));
        assert_eq!(pair("a.py", t, 23), None);
        assert_eq!(pair("a.txt", "(]", 0), None);
        assert_eq!(pair("a.txt", "abc", 1), None);
    }
}
