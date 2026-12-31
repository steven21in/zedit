//! One text: its letters in pieces (a rope, so a large file edits as fast as a small one),
//! caret, selection, undo, and how it is written in its file (encoding, line ends).
//!
//! Undo keeps whole earlier texts. That is cheap: a copy of a rope shares everything that
//! didn't change. It also makes any edit, a replace of 700,000 matches too, one step.

use crate::field::To;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use crop::Rope;

mod block;
mod lines;
pub use block::Block;
pub use lines::Case;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coding {
    Utf8,
    /// UTF-8 with the three marker bytes some Windows programs put first.
    Utf8Mark,
    Utf16Le,
    Utf16Be,
    /// Western European, one byte for each letter (Windows-1252).
    Western,
}

impl Coding {
    pub fn name(self) -> &'static str {
        match self {
            Coding::Utf8 => "UTF-8",
            Coding::Utf8Mark => "UTF-8 with marker",
            Coding::Utf16Le => "UTF-16",
            Coding::Utf16Be => "UTF-16 (big endian)",
            Coding::Western => "Western (1252)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ends {
    Windows,
    Unix,
    /// Both kinds: they stay in the text as they are.
    Mixed,
}

impl Ends {
    pub fn name(self) -> &'static str {
        match self {
            Ends::Windows => "Windows line ends",
            Ends::Unix => "Unix line ends",
            Ends::Mixed => "Mixed line ends",
        }
    }
}

/// What 0x80 to 0x9F mean in Windows-1252 (the five unused ones stand for themselves).
#[rustfmt::skip]
const WESTERN: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0x8D, 0x17D, 0x8F,
    0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0x9D, 0x17E, 0x178,
];

fn to_western(c: char) -> Option<u8> {
    match c as u32 {
        v @ (0..=0x7F | 0xA0..=0xFF) => Some(v as u8),
        v => WESTERN.iter().position(|&w| w as u32 == v).map(|i| 0x80 + i as u8),
    }
}

/// The text of a file, and how it was written. None: it has UTF-16 that isn't valid, which
/// couldn't be saved again as it was.
pub fn read(data: Vec<u8>) -> Option<(String, Coding, Ends)> {
    let utf16 = |b: &[u8], unit: fn([u8; 2]) -> u16| {
        let even = b.len() % 2 == 0;
        let t: Result<String, _> = char::decode_utf16(b.chunks_exact(2).map(|c| unit([c[0], c[1]]))).collect();
        t.ok().filter(|_| even)
    };
    let (text, coding) = match data.as_slice() {
        [0xFF, 0xFE, rest @ ..] => (utf16(rest, u16::from_le_bytes)?, Coding::Utf16Le),
        [0xFE, 0xFF, rest @ ..] => (utf16(rest, u16::from_be_bytes)?, Coding::Utf16Be),
        [0xEF, 0xBB, 0xBF, rest @ ..] if core::str::from_utf8(rest).is_ok() => (String::from_utf8_lossy(rest).into_owned(), Coding::Utf8Mark),
        _ => match String::from_utf8(data) {
            Ok(t) => (t, Coding::Utf8),
            Err(e) => {
                let b = e.into_bytes();
                (b.iter().map(|&b| if (0x80..0xA0).contains(&b) { char::from_u32(WESTERN[b as usize - 0x80] as u32).unwrap_or('?') } else { b as char }).collect(), Coding::Western)
            }
        },
    };
    let (mut lines, mut windows) = (0, 0);
    let mut before = 0;
    for &b in text.as_bytes() {
        if b == b'\n' {
            lines += 1;
            windows += (before == b'\r') as usize;
        }
        before = b;
    }
    Some(match windows {
        0 => (text, coding, Ends::Unix),
        n if n == lines => (without_returns(&text), coding, Ends::Windows),
        _ => (text, coding, Ends::Mixed),
    })
}

/// `\r\n` as `\n`.
fn without_returns(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut from = 0;
    while let Some(i) = t[from..].find("\r\n") {
        out.push_str(&t[from..from + i]);
        out.push('\n');
        from += i + 2;
    }
    out.push_str(&t[from..]);
    out
}

/// 0: a gap, 1: part of a word, 2: a sign. (As in field.rs, so the keys do the same.)
pub fn class(c: char) -> u8 {
    match c {
        c if c.is_whitespace() => 0,
        c if c.is_alphanumeric() || matches!(c, '_' | '\'' | '\u{2019}') => 1,
        _ => 2,
    }
}

/// Columns `c` takes at column `col`.
pub fn cells(c: char, col: usize, tab: usize) -> usize {
    match c {
        '\t' => tab - col % tab,
        // Accents that sit on the letter before.
        '\u{300}'..='\u{36F}' | '\u{200B}'..='\u{200F}' | '\u{FE00}'..='\u{FE0F}' => 0,
        _ => 1,
    }
}

/// The last change, so typing a word is one step to undo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Run {
    Typing,
    Removing,
    Other,
}

struct Step {
    text: Rope,
    at: usize,
    from: usize,
    version: u64,
    /// The replace in all open files this step belongs to (0: none).
    group: u32,
    block: Option<Block>,
    marks: Vec<usize>,
    /// The first line it changed.
    line: usize,
    /// About how much memory it holds that other steps don't share.
    cost: usize,
}

/// Another view of the same text, for Split View: its caret, and what it is scrolled to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pin {
    pub at: usize,
    pub from: usize,
    pub block: Option<Block>,
    pub top: usize,
    pub off: i32,
    pub left: i32,
}

const STEPS_MAX: usize = 2000;
const COST_MAX: usize = 400 << 20;
pub const TAB: usize = 4;

pub struct Doc {
    text: Rope,
    at: usize,
    from: usize,
    /// The column Up and Down try to keep.
    want: Option<usize>,
    block: Option<Block>,
    /// Lines with a bookmark, in order.
    marks: Vec<usize>,
    /// The view on the other side of Split View, when it shows this text too.
    pub pin: Option<Pin>,
    /// Lines before this one are as they were when it was last taken (`take_changed`).
    changed: usize,
    run: Run,
    past: Vec<Step>,
    next: Vec<Step>,
    version: u64,
    /// The version given last (each text gets a number of its own).
    given: u64,
    saved: u64,
    pub coding: Coding,
    pub ends: Ends,
}

impl Default for Doc {
    fn default() -> Doc {
        Doc::new("", Coding::Utf8, Ends::Windows)
    }
}

impl Doc {
    pub fn new(text: &str, coding: Coding, ends: Ends) -> Doc {
        Doc { text: Rope::from(text), at: 0, from: 0, want: None, block: None, marks: Vec::new(), pin: None, changed: 0, run: Run::Other, past: Vec::new(), next: Vec::new(), version: 0, given: 0, saved: 0, coding, ends }
    }

    pub fn open(data: Vec<u8>) -> Option<Doc> {
        let (t, coding, ends) = read(data)?;
        Some(Doc::new(&t, coding, ends))
    }

    /// The file's bytes. Text that the old encoding can't write makes it UTF-8.
    pub fn bytes(&mut self) -> Vec<u8> {
        if self.coding == Coding::Western && !self.text.chars().all(|c| to_western(c).is_some()) {
            self.coding = Coding::Utf8;
        }
        let returns = self.ends == Ends::Windows;
        let extra = if returns { self.lines() } else { 0 };
        let mut out = Vec::with_capacity(self.text.byte_len() + extra + 3);
        if matches!(self.coding, Coding::Utf8 | Coding::Utf8Mark) {
            if self.coding == Coding::Utf8Mark {
                out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            }
            for piece in self.text.chunks() {
                let mut rest = piece;
                while returns && let Some(i) = rest.find('\n') {
                    out.extend_from_slice(&rest.as_bytes()[..i]);
                    out.extend_from_slice(b"\r\n");
                    rest = &rest[i + 1..];
                }
                out.extend_from_slice(rest.as_bytes());
            }
            return out;
        }
        let mut put = |c: char| match self.coding {
            Coding::Western => out.extend(to_western(c)),
            _ => {
                for u in c.encode_utf16(&mut [0; 2]) {
                    out.extend_from_slice(&if self.coding == Coding::Utf16Le { u.to_le_bytes() } else { u.to_be_bytes() });
                }
            }
        };
        if self.coding != Coding::Western {
            put('\u{FEFF}');
        }
        for c in self.text.chars() {
            if c == '\n' && returns {
                put('\r');
            }
            put(c);
        }
        out
    }

    pub fn text(&self) -> &Rope {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.byte_len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn at(&self) -> usize {
        self.at
    }

    /// The other end of the selection.
    pub fn from(&self) -> usize {
        self.from
    }

    /// What is selected (empty: nothing).
    pub fn selected(&self) -> Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }

    pub fn part(&self, r: Range<usize>) -> String {
        use alloc::string::ToString;
        self.text.byte_slice(r).to_string()
    }

    /// The first letters of line `line`, up to `n` bytes.
    pub fn head(&self, line: usize, n: usize) -> String {
        let at = self.line_start(line);
        self.part(at..self.whole(self.line_end(line).min(at + n)))
    }

    /// Changes with every edit, and comes back with undo.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn dirty(&self) -> bool {
        self.version != self.saved
    }

    pub fn saved(&mut self) {
        self.saved = self.version;
        self.run = Run::Other;
    }

    /// Encoding or line ends were changed: there is something to save.
    pub fn touched(&mut self) {
        self.saved = u64::MAX;
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.next.is_empty()
    }

    // ---- lines and columns ----

    /// How many lines there are; after a last line end comes one more, empty line.
    pub fn lines(&self) -> usize {
        let n = self.text.line_len();
        if self.is_empty() || self.text.byte(self.len() - 1) == b'\n' { n + 1 } else { n }
    }

    pub fn line_of(&self, at: usize) -> usize {
        self.text.line_of_byte(at)
    }

    pub fn line_start(&self, line: usize) -> usize {
        if line >= self.text.line_len() { if line >= self.lines() { self.len() } else { self.text.byte_of_line(self.text.line_len()) } } else { self.text.byte_of_line(line) }
    }

    /// Where line `line` ends, before its line end.
    pub fn line_end(&self, line: usize) -> usize {
        self.line_start(line) + self.line(line).map_or(0, |l| l.byte_len())
    }

    /// Line `line` without its line end (None: the empty last one).
    pub fn line(&self, line: usize) -> Option<crop::RopeSlice<'_>> {
        (line < self.text.line_len()).then(|| self.text.line(line))
    }

    /// The column of `at` in its line.
    pub fn column(&self, at: usize) -> usize {
        let start = self.line_start(self.line_of(at));
        self.text.byte_slice(start..at).chars().fold(0, |n, c| n + cells(c, n, TAB))
    }

    /// The place in `line` nearest to column `col`.
    pub fn at_column(&self, line: usize, col: usize) -> usize {
        let start = self.line_start(line);
        let (mut at, mut n) = (start, 0);
        for c in self.line(line).iter().flat_map(|l| l.chars()) {
            let w = cells(c, n, TAB);
            if w > 0 && (n >= col || (col - n) * 2 < w) {
                break;
            }
            n += w;
            at += c.len_utf8();
        }
        at
    }

    /// The nearest place at or before `i` that isn't inside a letter.
    fn whole(&self, i: usize) -> usize {
        let mut i = i.min(self.len());
        while !self.text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    /// The word, or gap, or signs around `at`.
    pub fn word(&self, at: usize) -> Range<usize> {
        let line = self.line_of(at);
        let (start, end) = (self.line_start(line), self.line_end(line));
        let at = at.min(end);
        let after = self.text.byte_slice(at..end).chars().next();
        let before = self.text.byte_slice(start..at).chars().next_back();
        // At a word's end it is that word.
        let Some(kind) = (match (before.map(class), after.map(class)) {
            (Some(1), Some(k)) if k != 1 => Some(1),
            (b, a) => a.or(b),
        }) else {
            return at..at;
        };
        let same = |c: &char| class(*c) == kind;
        let left: usize = self.text.byte_slice(start..at).chars().rev().take_while(same).map(char::len_utf8).sum();
        let right: usize = self.text.byte_slice(at..end).chars().take_while(same).map(char::len_utf8).sum();
        at - left..at + right
    }

    // ---- the caret ----

    /// The caret at `at` with what is between it and `from` selected.
    pub fn put(&mut self, at: usize, from: usize) {
        (self.at, self.from) = (self.whole(at), self.whole(from));
        self.run = Run::Other;
        self.want = None;
        self.block = None;
    }

    pub fn select_all(&mut self) {
        self.put(self.len(), 0);
    }

    fn find(&self, to: To) -> usize {
        let at = self.at;
        let before = || self.text.byte_slice(..at).chars().rev();
        let after = || self.text.byte_slice(at..).chars();
        let line = self.line_of(at);
        match to {
            // (A line end of two characters is passed in one step.)
            To::Left => {
                let mut b = before();
                match (b.next(), b.next()) {
                    (Some('\n'), Some('\r')) => at - 2,
                    (Some(c), _) => at - c.len_utf8(),
                    _ => at,
                }
            }
            To::Right => {
                let mut a = after();
                match (a.next(), a.next()) {
                    (Some('\r'), Some('\n')) => at + 2,
                    (Some(c), _) => at + c.len_utf8(),
                    _ => at,
                }
            }
            To::WordLeft => {
                let gap: usize = before().take_while(|&c| class(c) == 0).map(char::len_utf8).sum();
                let kind = self.text.byte_slice(..at - gap).chars().next_back().map(class);
                at - gap - self.text.byte_slice(..at - gap).chars().rev().take_while(|&c| Some(class(c)) == kind).map(char::len_utf8).sum::<usize>()
            }
            To::WordRight => {
                let kind = after().next().map(class).filter(|&k| k != 0);
                let word: usize = after().take_while(|&c| Some(class(c)) == kind).map(char::len_utf8).sum();
                at + word + self.text.byte_slice(at + word..).chars().take_while(|&c| class(c) == 0).map(char::len_utf8).sum::<usize>()
            }
            // First to where the writing starts, then to the edge.
            To::Home => {
                let start = self.line_start(line);
                let indent = start + self.line(line).map_or(0, |l| l.chars().take_while(|c| matches!(c, ' ' | '\t')).count());
                if at == indent { start } else { indent }
            }
            To::End => self.line_end(line),
            To::Top => 0,
            To::Bottom => self.len(),
        }
    }

    pub fn go(&mut self, to: To, select: bool) {
        let sel = self.selected();
        // Without Shift an arrow leaves the selection at that end of it.
        let at = match to {
            To::Left if !select && !sel.is_empty() => sel.start,
            To::Right if !select && !sel.is_empty() => sel.end,
            _ => self.find(to),
        };
        self.put(at, if select { self.from } else { at });
    }

    /// Up (less than 0) or down `n` lines, keeping the column.
    pub fn go_lines(&mut self, n: isize, select: bool) {
        let col = self.want.unwrap_or_else(|| self.column(self.at));
        let to = self.line_of(self.at) as isize + n;
        let last = self.lines() as isize - 1;
        let at = if to < 0 { 0 } else if to > last { self.len() } else { self.at_column(to as usize, col) };
        self.put(at, if select { self.from } else { at });
        self.want = Some(col);
    }

    // ---- changes ----

    fn remember(&mut self, run: Run, cost: usize, group: u32) {
        if run != self.run || run == Run::Other {
            self.past.push(Step { text: self.text.clone(), at: self.at, from: self.from, version: self.version, group, block: self.block, marks: self.marks.clone(), line: usize::MAX, cost: cost + 4096 });
            let mut held: usize = self.past.iter().map(|s| s.cost).sum();
            while self.past.len() > 1 && (self.past.len() > STEPS_MAX || held > COST_MAX) {
                held -= self.past.remove(0).cost;
            }
        }
        self.run = run;
        self.next.clear();
        self.given += 1;
        self.version = self.given;
        self.want = None;
    }

    fn change(&mut self, r: Range<usize>, with: &str, run: Run) {
        self.remember(run, r.len(), 0);
        let (a, b) = (self.line_of(r.start), self.line_of(r.end));
        self.touch(a);
        let starts = |at: usize, line: usize| at == self.line_start(line);
        let start = starts(r.start, a);
        let whole = start && starts(r.end, b) && (with.is_empty() || with.ends_with('\n'));
        let new = with.bytes().filter(|b| *b == b'\n').count();
        self.move_marks(a, b - a, new, start, whole);
        if let Some(p) = &mut self.pin {
            let to = |at: usize| if at >= r.end { at - r.len() + with.len() } else { at.min(r.start) };
            (p.at, p.from, p.block) = (to(p.at), to(p.from), None);
            p.top = match p.top {
                t if t > b => t - (b - a) + new,
                t if t > a => t.min(a + new),
                t => t,
            };
        }
        self.block = None;
        self.at = r.start + with.len();
        self.from = self.at;
        self.text.replace(r, with);
    }

    /// Line `line` is the first one of a change.
    fn touch(&mut self, line: usize) {
        self.changed = self.changed.min(line);
        if let Some(s) = self.past.last_mut() {
            s.line = s.line.min(line);
        }
    }

    /// The first line that changed since this was asked last (none did: past the end).
    pub fn take_changed(&mut self) -> usize {
        core::mem::replace(&mut self.changed, usize::MAX)
    }

    /// Change places with the other view.
    pub fn swap_pin(&mut self, top: &mut usize, off: &mut i32, left: &mut i32) {
        let Some(p) = self.pin else { return };
        self.pin = Some(Pin { at: self.at, from: self.from, block: self.block, top: *top, off: *off, left: *left });
        (self.at, self.from, self.block) = (self.whole(p.at), self.whole(p.from), p.block);
        (*top, *off, *left) = (p.top.min(self.lines() - 1), p.off, p.left);
    }

    /// Put `with` in place of `r`, as one step to undo.
    pub fn replace(&mut self, r: Range<usize>, with: &str) {
        self.change(r, with, Run::Other);
    }

    /// Everything new, as one step to undo (with others of `group`).
    pub fn replace_all(&mut self, text: &str, group: u32) {
        let line = self.line_of(self.at);
        let lines = self.lines();
        self.remember(Run::Other, self.len(), group);
        self.touch(0);
        self.text = Rope::from(text);
        self.block = None;
        if self.lines() != lines {
            self.marks.retain(|m| *m < self.text.line_len());
        }
        self.at = self.line_start(line);
        self.from = self.at;
    }

    /// A letter was typed: it replaces what is selected.
    pub fn insert(&mut self, c: char) {
        if let Some(b) = self.block {
            let t = String::from(c);
            self.block_put(b, |_| &t, if b.columns().is_empty() { Run::Typing } else { Run::Other });
            self.run = Run::Typing;
            return;
        }
        let sel = self.selected();
        // (A new word is a new step to undo.)
        let run = if sel.is_empty() && !c.is_whitespace() { Run::Typing } else { Run::Other };
        self.change(sel, c.encode_utf8(&mut [0; 4]), run);
        self.run = Run::Typing;
    }

    /// Paste.
    pub fn insert_text(&mut self, t: &str) {
        let t = if self.ends == Ends::Mixed { String::from(t) } else { without_returns(t) };
        match self.block {
            Some(b) => self.block_paste(b, &t),
            None => self.change(self.selected(), &t, Run::Other),
        }
    }

    /// Enter: the new line starts where this one's writing does.
    pub fn enter(&mut self) {
        let sel = self.selected();
        let start = self.line_start(self.line_of(sel.start));
        let mut t = String::from("\n");
        t.extend(self.text.byte_slice(start..sel.start).chars().take_while(|c| matches!(c, ' ' | '\t')));
        self.change(sel, &t, Run::Other);
    }

    /// What Tab puts in: spaces where the file uses them to indent.
    fn indent(&self) -> &'static str {
        let mut two = false;
        for l in self.text.lines().take(2000) {
            let mut c = l.chars();
            match c.next() {
                Some('\t') => return "\t",
                Some(' ') => match c.take_while(|c| *c == ' ').count() + 1 {
                    2 => two = true,
                    n if n % 4 == 0 => return if two { "  " } else { "    " },
                    _ => {}
                },
                _ => {}
            }
        }
        if two { "  " } else { "\t" }
    }

    /// Tab, or Shift+Tab (`back`): with lines selected it moves them all.
    pub fn tab(&mut self, back: bool) {
        if let Some(b) = self.block.filter(|_| !back) {
            let step = self.indent();
            return self.block_put(b, |_| step, Run::Other);
        }
        let sel = self.selected();
        let (a, mut b) = (self.line_of(sel.start), self.line_of(sel.end));
        if a == b && !back {
            let t = match self.indent() {
                "\t" => String::from("\t"),
                t => " ".repeat(t.len() - self.column(sel.start) % t.len()),
            };
            return self.change(sel, &t, Run::Other);
        }
        // A last line of which nothing is selected stays.
        if b > a && sel.end == self.line_start(b) {
            b -= 1;
        }
        let step = self.indent();
        let r = self.line_start(a)..self.line_end(b);
        let old = self.part(r.clone());
        let mut new = String::with_capacity(old.len() + (b - a + 1) * step.len());
        for (i, l) in old.split('\n').enumerate() {
            if i > 0 {
                new.push('\n');
            }
            if !back {
                if !l.trim_end_matches('\r').is_empty() {
                    new.push_str(step);
                }
                new.push_str(l);
            } else if let Some(l) = l.strip_prefix('\t') {
                new.push_str(l);
            } else {
                let n = l.bytes().take(if step == "\t" { TAB } else { step.len() }).take_while(|b| *b == b' ').count();
                new.push_str(&l[n..]);
            }
        }
        if new == old {
            return;
        }
        let n = new.len();
        self.change(r.clone(), &new, Run::Other);
        if a == b && sel.is_empty() {
            let at = (sel.start + n).saturating_sub(old.len()).max(r.start);
            self.put(at, at);
        } else {
            self.put(r.start + n, r.start);
        }
    }

    pub fn remove(&mut self, to: To) {
        if let Some(b) = self.block {
            return self.block_remove(b, to);
        }
        let sel = self.selected();
        let r = if sel.is_empty() {
            let to = self.find(to);
            self.at.min(to)..self.at.max(to)
        } else {
            sel
        };
        if !r.is_empty() {
            let one = r.len() <= 4 && self.text.byte_slice(r.clone()).chars().count() == 1;
            self.change(r, "", if one { Run::Removing } else { Run::Other });
        }
    }

    /// Undo (or do again). The group of the step that was taken back (0: none).
    pub fn undo(&mut self, again: bool) -> u32 {
        let (take, keep) = if again { (&mut self.next, &mut self.past) } else { (&mut self.past, &mut self.next) };
        let Some(s) = take.pop() else { return 0 };
        keep.push(Step { text: core::mem::replace(&mut self.text, s.text), at: self.at, from: self.from, version: self.version, group: s.group, block: self.block, marks: self.marks.clone(), line: s.line, cost: s.cost });
        // (Bookmarks set since then stay, where the lines are still the same ones.)
        if self.text.line_len() != keep.last().map_or(0, |s| s.text.line_len()) {
            self.marks = s.marks;
        }
        self.block = s.block;
        self.changed = self.changed.min(s.line);
        (self.at, self.from, self.version) = (s.at, s.from, s.version);
        self.run = Run::Other;
        self.want = None;
        s.group
    }

    /// The group of the step undo (or redo) would take next.
    pub fn next_group(&self, again: bool) -> u32 {
        if again { &self.next } else { &self.past }.last().map_or(0, |s| s.group)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::vec;

    fn doc(t: &str) -> Doc {
        Doc::new(t, Coding::Utf8, Ends::Unix)
    }

    /// The text with [ ] round the selection, or | at the caret.
    fn marked(d: &Doc) -> String {
        let (mut t, s) = (d.part(0..d.len()), d.selected());
        if s.is_empty() {
            t.insert(s.end, '|');
        } else {
            t.insert(s.end, ']');
            t.insert(s.start, '[');
        }
        t
    }

    #[test]
    fn files_come_back_as_they_were() {
        let files: [&[u8]; 9] = [
            b"",
            b"one\ntwo\n",
            b"one\r\ntwo\r\n\r\nend",
            b"mixed\r\nends\nhere\r",
            b"\xEF\xBB\xBFmarker\r\n",
            b"caf\xE9 \x80 \x81\r\n",
            b"\xFF\xFEa\0\r\0\n\0\x3D\xD8\x00\xDE",
            b"\xFE\xFF\0a\0\n",
            "gr\u{fc}n \u{1F600}\n".as_bytes(),
        ];
        for f in files {
            assert_eq!(Doc::open(f.to_vec()).unwrap().bytes(), f);
        }
        let d = Doc::open(files[2].to_vec()).unwrap();
        assert_eq!((d.ends, d.lines(), d.part(0..7).as_str()), (Ends::Windows, 4, "one\ntwo"));
        assert_eq!(Doc::open(files[3].to_vec()).unwrap().ends, Ends::Mixed);
        assert_eq!(Doc::open(files[5].to_vec()).unwrap().part(0..9), "caf\u{e9} \u{20ac}");
        // Half a letter in UTF-16 couldn't be written back.
        assert!(Doc::open(b"\xFF\xFE\x3D\xD8".to_vec()).is_none());
        assert!(Doc::open(b"\xFF\xFEa".to_vec()).is_none());
    }

    #[test]
    fn letters_the_old_encoding_lacks_make_it_utf8() {
        let mut d = Doc::open(b"caf\xE9".to_vec()).unwrap();
        d.go(To::Bottom, false);
        d.insert('\u{20ac}');
        assert_eq!(d.bytes(), b"caf\xE9\x80");
        d.insert('\u{3b1}');
        assert_eq!(d.bytes(), "caf\u{e9}\u{20ac}\u{3b1}".as_bytes());
        assert_eq!(d.coding, Coding::Utf8);
    }

    #[test]
    fn lines_and_columns() {
        let d = doc("ab\n\tc\n");
        assert_eq!((d.lines(), d.line_start(1), d.line_end(1), d.line_start(2), d.line_end(2)), (3, 3, 5, 6, 6));
        assert_eq!((d.column(4), d.column(5), d.line_of(6)), (4, 5, 2));
        assert_eq!((d.at_column(1, 1), d.at_column(1, 3), d.at_column(1, 99), d.at_column(0, 1)), (3, 4, 5, 1));
        assert_eq!((doc("").lines(), doc("a").lines(), doc("\n").lines()), (1, 1, 2));
    }

    #[test]
    fn moving() {
        let mut d = doc("  one two\nx\nlonger line");
        d.go(To::End, false);
        d.go(To::Home, false);
        assert_eq!(marked(&d), "  |one two\nx\nlonger line");
        d.go(To::Home, false);
        assert_eq!(d.at(), 0);
        d.go(To::End, false);
        d.go(To::WordLeft, true);
        assert_eq!(marked(&d), "  one [two]\nx\nlonger line");
        // The column is kept over a short line.
        d.put(9, 9);
        d.go_lines(1, false);
        assert_eq!(marked(&d), "  one two\nx|\nlonger line");
        d.go_lines(1, true);
        assert_eq!(marked(&d), "  one two\nx[\nlonger li]ne");
        d.go_lines(5, false);
        assert_eq!(d.at(), d.len());
        d.go_lines(-9, false);
        assert_eq!(d.at(), 0);
        d.go(To::WordRight, false);
        d.go(To::WordRight, false);
        d.go(To::WordRight, false);
        assert_eq!(marked(&d), "  one two\n|x\nlonger line");
        assert_eq!((d.word(3), d.word(5), d.word(10)), (2..5, 2..5, 10..11));
        // A Windows line end inside a mixed file is one step.
        let mut d = Doc::open(b"a\r\nb\nc".to_vec()).unwrap();
        d.put(1, 1);
        d.go(To::Right, false);
        assert_eq!(d.at(), 3);
        d.remove(To::Left);
        assert_eq!(d.bytes(), b"ab\nc");
    }

    #[test]
    fn undo_goes_word_by_word() {
        let mut d = doc("");
        "red blue".chars().for_each(|c| d.insert(c));
        assert!(d.dirty());
        d.undo(false);
        assert_eq!(marked(&d), "red|");
        d.undo(false);
        d.undo(false);
        assert_eq!((marked(&d).as_str(), d.dirty(), d.can_undo()), ("|", false, false));
        d.undo(true);
        d.undo(true);
        d.undo(true);
        assert_eq!(marked(&d), "red blue|");
        d.saved();
        d.remove(To::Left);
        d.remove(To::Left);
        assert_eq!(marked(&d), "red bl|");
        d.undo(false);
        assert_eq!((marked(&d).as_str(), d.dirty()), ("red blue|", false));
        // A new change after an undo isn't the saved text, however many steps away.
        d.undo(false);
        d.insert('x');
        assert!(d.dirty());
        assert!(!d.can_redo());
        // Everything replaced is one step.
        let v = d.version();
        d.replace_all("a\nb", 7);
        assert_eq!((d.next_group(false), d.undo(false), d.version()), (7, 7, v));
    }

    #[test]
    fn enter_and_tab_indent() {
        let mut d = doc("if x:\n    a");
        d.go(To::Bottom, false);
        d.enter();
        d.tab(false);
        assert_eq!(marked(&d), "if x:\n    a\n        |");
        d.tab(true);
        assert_eq!(marked(&d), "if x:\n    a\n    |");
        let mut d = doc("a\n\nb\nc");
        d.put(5, 0);
        d.tab(false);
        assert_eq!(marked(&d), "[\ta\n\n\tb]\nc");
        d.tab(true);
        assert_eq!(marked(&d), "[a\n\nb]\nc");
        d.undo(false);
        d.undo(false);
        assert_eq!(marked(&d), "[a\n\nb\n]c");
        let mut d = doc("a");
        d.put(0, 1);
        d.insert_text("x\r\ny");
        assert_eq!(d.bytes(), b"x\ny");
    }

    /// Compared with a plain string, over many edits that come from a fixed sequence.
    #[test]
    fn edits_match_a_plain_string() {
        let mut d = doc("");
        let mut plain = String::new();
        let mut texts = vec![String::new()];
        let mut seed = 7u32;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize % n
        };
        for i in 0..400 {
            let (a, b) = (roll(plain.len() + 1), roll(plain.len() + 1));
            let (a, b) = (a.min(b), a.max(b).min(a.min(b) + 30));
            let new = format!("{}{}", ["", "x", "two\nlines ", "\n"][roll(4)], i);
            d.replace(a..b, &new);
            plain.replace_range(a..b, &new);
            texts.push(plain.clone());
            assert_eq!(d.lines(), plain.split('\n').count());
        }
        assert_eq!(d.part(0..d.len()), plain);
        for t in texts.iter().rev().skip(1) {
            d.undo(false);
            assert_eq!(&d.part(0..d.len()), t);
        }
    }
}
