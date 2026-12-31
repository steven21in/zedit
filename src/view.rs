//! A tab: its text with where it is scrolled to, and where every letter goes.

use crate::canvas::{Canvas, Rect, rect};
use crate::doc::{Doc, Pin, TAB, cells};
use crate::find::{Finder, Search, Template};
use crate::mono::Mono;
use crate::syntax::{Code, Ink};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

pub const BG: u32 = 0x0F1218;
pub const TEXT: u32 = 0xE9EBF0;
pub const DIM: u32 = 0x8B91A0;
const NUMBER: u32 = 0x565C6B;
const LINE: u32 = 0x1A1E28;
const SELECTED: u32 = 0x1F4F86;
pub const HIT: u32 = 0x5A4A14;
const HIT_NOW: u32 = 0xFFC83D;
pub const OLD: u32 = 0x5C1F27;
pub const OLD_INK: u32 = 0xD99AA2;
pub const NEW: u32 = 0x174A2B;
pub const NEW_INK: u32 = 0xA9E8BE;
pub const ACCENT: u32 = 0x0A84FF;
/// Behind the two brackets that belong together.
const PAIR: u32 = 0x3B4252;

/// What is being looked for, for marking it in the text.
pub struct Marks<'a> {
    pub finder: &'a Finder,
    /// The new text, to show beside the old.
    pub with: Option<&'a Template>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Plain,
    /// Part of match n.
    Hit(usize),
    /// Text that would replace match n.
    New(usize),
}

/// One letter on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    /// Its place in the text (of new text: where the match ends).
    pub at: usize,
    c: char,
    kind: Kind,
    /// From the line's start, and how many columns it takes.
    col: usize,
    w: usize,
}

/// How letters are laid out in the window now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    pub text: Rect,
    /// Where the line numbers are.
    pub gutter: Rect,
    pub size: i32,
    /// Height of a row, width of a letter.
    pub row: i32,
    pub cell: f32,
    /// Letters in a row, when long lines are wrapped.
    pub wrap: Option<usize>,
}

/// What a side of the window shows besides the text.
#[derive(Clone, Copy, Default)]
pub struct Look {
    pub caret: bool,
    /// Typing goes to this side.
    pub front: bool,
    /// The bracket at the caret, and its other half.
    pub pair: Option<(usize, usize)>,
}

pub struct Tab {
    pub doc: Doc,
    pub name: String,
    /// The folder it is in, as the desktop names it (empty: never saved).
    pub place: String,
    /// The first line shown, and how far (pixels) it is scrolled out at the top.
    pub top: usize,
    pub off: i32,
    pub left: i32,
    pub search: Option<Search>,
    /// The text's version the search is of.
    pub searched: u64,
    pub code: Code,
}

impl Tab {
    pub fn new(doc: Doc, name: String, place: String) -> Tab {
        let code = Code::new(&name);
        Tab { doc, name, place, top: 0, off: 0, left: 0, search: None, searched: 0, code }
    }

    /// Look at the text from one more place: the other side of Split View starts here too.
    pub fn pin(&mut self) {
        let d = &self.doc;
        self.doc.pin = Some(Pin { at: d.at(), from: d.from(), block: d.block(), top: self.top, off: self.off, left: self.left });
    }

    /// Change places with the other side.
    pub fn swap_pin(&mut self) {
        self.doc.swap_pin(&mut self.top, &mut self.off, &mut self.left);
    }

    /// The matches, if they are of the text as it is now.
    pub fn found(&self) -> Option<&Search> {
        self.search.as_ref().filter(|_| self.searched == self.doc.version())
    }

    /// The letters of `line`, as far as column `upto`.
    fn laid(&self, line: usize, upto: usize, marks: Option<&Marks>) -> Vec<Cell> {
        let mut out = Vec::new();
        let start = self.doc.line_start(line);
        let end = self.doc.line_end(line);
        let (mut at, mut col) = (start, 0);
        let mut hits: &[(u32, u32)] = &[];
        let mut n = 0;
        if marks.is_some() && let Some(s) = self.found() {
            n = s.hits.partition_point(|h| (h.1 as usize) < start);
            let past = s.hits.partition_point(|h| (h.0 as usize) <= end);
            hits = &s.hits[n.min(past)..past];
        }
        let mut hits = hits.iter().map(|h| h.0 as usize..h.1 as usize).peekable();
        // New text comes right after the match it replaces.
        let new = |out: &mut Vec<Cell>, col: &mut usize, n: usize, r: &Range<usize>| {
            let (Some(m), Some(s)) = (marks, self.found()) else { return };
            let Some(with) = m.with else { return };
            for c in m.finder.replacement(&s.text, s.range.clone(), r.clone(), with).chars() {
                let c = if c == '\n' { '\u{21B5}' } else { c };
                let w = cells(c, *col, TAB);
                out.push(Cell { at: r.end, c, kind: Kind::New(n), col: *col, w });
                *col += w;
            }
        };
        for c in self.doc.line(line).iter().flat_map(|l| l.chars()) {
            while let Some(h) = hits.next_if(|h| h.end <= at) {
                new(&mut out, &mut col, n, &h);
                n += 1;
            }
            if col > upto {
                return out;
            }
            let kind = if hits.peek().is_some_and(|h| h.contains(&at)) { Kind::Hit(n) } else { Kind::Plain };
            let w = cells(c, col, TAB);
            out.push(Cell { at, c, kind, col, w });
            col += w;
            at += c.len_utf8();
        }
        while let Some(h) = hits.next_if(|h| h.end <= at) {
            new(&mut out, &mut col, n, &h);
            n += 1;
        }
        out
    }

    fn cells(&self, line: usize, m: &Metrics, marks: Option<&Marks>) -> Vec<Cell> {
        let upto = if m.wrap.is_some() { usize::MAX } else { ((self.left + m.text.w) as f32 / m.cell) as usize + 1 };
        self.laid(line, upto, marks)
    }

    /// The caret as (line, row in it, column in the row), and that row's first column.
    fn place(&self, at: usize, m: &Metrics, marks: Option<&Marks>) -> (usize, usize, usize) {
        let line = self.doc.line_of(at);
        let l = self.laid(line, usize::MAX, marks);
        let rows = rows(&l, m.wrap);
        let i = l.iter().position(|c| !matches!(c.kind, Kind::New(_)) && c.at >= at).unwrap_or(l.len());
        let row = rows.iter().rposition(|&r| r <= i).unwrap_or(0);
        let first = l.get(rows[row]).map_or(0, |c| c.col);
        let col = l.get(i).map_or_else(|| l.last().map_or(0, |c| c.col + c.w), |c| c.col);
        (line, row, col - first)
    }

    fn height(&self, line: usize, m: &Metrics, marks: Option<&Marks>) -> i32 {
        match m.wrap {
            None => m.row,
            Some(_) => rows(&self.laid(line, usize::MAX, marks), m.wrap).len() as i32 * m.row,
        }
    }

    /// Scroll by `by` pixels. False: it was at that end already.
    pub fn scroll(&mut self, by: i32, m: &Metrics, marks: Option<&Marks>) -> bool {
        let was = (self.top, self.off);
        let last = self.doc.lines() - 1;
        self.top = self.top.min(last);
        self.off += by;
        while self.off < 0 && self.top > 0 {
            self.top -= 1;
            self.off += self.height(self.top, m, marks);
        }
        self.off = self.off.max(0);
        while self.top < last {
            let h = self.height(self.top, m, marks);
            if self.off < h {
                break;
            }
            self.off -= h;
            self.top += 1;
        }
        // The end stays at the bottom of the window.
        if last - self.top <= (m.text.h / m.row.max(1)) as usize + 1 {
            let mut under = -self.off;
            for l in self.top..=last {
                under += self.height(l, m, marks);
            }
            let mut lack = m.text.h - under;
            while lack > 0 && (self.top, self.off) != (0, 0) {
                if self.off == 0 {
                    self.top -= 1;
                    self.off = self.height(self.top, m, marks);
                }
                let k = lack.min(self.off);
                self.off -= k;
                lack -= k;
            }
        }
        was != (self.top, self.off)
    }

    /// Sideways, when lines aren't wrapped.
    pub fn slide(&mut self, by: i32, m: &Metrics) {
        if m.wrap.is_some() {
            self.left = 0;
            return;
        }
        // As far as the longest line in view.
        let n = (m.text.h / m.row.max(1)) as usize + 1;
        let far = (self.top..(self.top + n).min(self.doc.lines())).map(|l| self.doc.column(self.doc.line_end(l))).max().unwrap_or(0);
        let far = (far as f32 * m.cell) as i32 + m.text.w / 8 - m.text.w;
        self.left = (self.left + by).clamp(0, far.max(self.left).max(0));
    }

    /// Bring the caret into view: just so, or into the middle when it is far away.
    pub fn show_caret(&mut self, m: &Metrics, marks: Option<&Marks>) {
        let (line, row, col) = self.place(self.doc.at(), m, marks);
        // (A block's corner can be past the line's end.)
        let col = col + self.doc.block().map_or(0, |b| b.at.1.saturating_sub(self.doc.column(self.doc.at())));
        let shown = (m.text.h / m.row.max(1)) as usize;
        self.top = self.top.min(self.doc.lines() - 1);
        let in_line = row as i32 * m.row;
        if line < self.top || line == self.top && in_line < self.off {
            let far = self.top - line > shown;
            (self.top, self.off) = (line, in_line);
            if far {
                self.scroll(-m.text.h / 3, m, marks);
            }
        } else if line - self.top > shown * 2 {
            (self.top, self.off) = (line, in_line);
            self.scroll(-m.text.h / 2, m, marks);
        } else {
            let y: i32 = (self.top..line).map(|l| self.height(l, m, marks)).sum::<i32>() + in_line - self.off;
            let over = y + m.row - m.text.h;
            if over > 0 {
                let far = over > m.text.h;
                self.scroll(over + if far { m.text.h / 2 } else { 0 }, m, marks);
            }
        }
        if m.wrap.is_some() {
            self.left = 0;
            return;
        }
        let x = (col as f32 * m.cell) as i32;
        let room = m.cell as i32 * 4;
        if x < self.left + room {
            self.left = (x - room).max(0);
        } else if x + room > self.left + m.text.w {
            self.left = x + room - m.text.w;
        }
    }

    /// The place in the text nearest to (x, y) of the window.
    pub fn at_point(&self, x: i32, y: i32, m: &Metrics, marks: Option<&Marks>) -> usize {
        let mut top = m.text.y - self.off;
        if y < m.text.y {
            return self.doc.line_start(self.top);
        }
        for line in self.top..self.doc.lines() {
            let l = self.cells(line, m, marks);
            let rows = rows(&l, m.wrap);
            let h = rows.len() as i32 * m.row;
            if y >= top + h {
                top += h;
                continue;
            }
            let r = ((y - top) / m.row) as usize;
            let end = rows.get(r + 1).copied().unwrap_or(l.len());
            let row = &l[rows[r]..end];
            let first = row.first().map_or(0, |c| c.col);
            let want = (x - m.text.x + self.left) as f32 / m.cell + first as f32;
            for c in row {
                if want < c.col as f32 + c.w as f32 / 2.0 {
                    return c.at;
                }
            }
            // Past the row's end: before the letter that wrapped, or the line's end.
            return match row.last() {
                Some(c) if end < l.len() => c.at,
                _ => self.doc.line_end(line),
            };
        }
        self.doc.len()
    }

    /// The line and column at (x, y), past the line's end too.
    pub fn corner_at(&self, x: i32, y: i32, m: &Metrics, marks: Option<&Marks>) -> (usize, usize) {
        let at = self.at_point(x, y, m, marks);
        let line = self.line_at(y, m, marks);
        let col = self.doc.column(at.clamp(self.doc.line_start(line), self.doc.line_end(line)));
        let past = at == self.doc.line_end(line) && m.wrap.is_none() && marks.is_none_or(|m| m.with.is_none());
        let want = ((x - m.text.x + self.left) as f32 / m.cell + 0.5).max(0.0) as usize;
        (line, if past { col.max(want) } else { col })
    }

    /// Where a corner of a block is on the screen.
    pub fn corner(&self, (line, col): (usize, usize), m: &Metrics, marks: Option<&Marks>) -> Option<(i32, i32)> {
        let at = self.doc.at_column(line, col);
        let (x, y) = self.point(at, m, marks)?;
        Some((x + (col.saturating_sub(self.doc.column(at)) as f32 * m.cell) as i32, y))
    }

    /// The line at height `y`.
    pub fn line_at(&self, y: i32, m: &Metrics, marks: Option<&Marks>) -> usize {
        self.doc.line_of(self.at_point(m.text.x, y, m, marks))
    }

    /// Up or down `n` rows as they are on the screen. (Lines, when they aren't wrapped.)
    pub fn go_rows(&mut self, n: isize, select: bool, m: &Metrics, marks: Option<&Marks>) {
        if m.wrap.is_none() {
            return self.doc.go_lines(n, select);
        }
        for _ in 0..n.unsigned_abs() {
            let (line, row, col) = self.place(self.doc.at(), m, marks);
            let l = self.laid(line, usize::MAX, marks);
            let count = rows(&l, m.wrap).len();
            let (to, row) = match n < 0 {
                true if row > 0 => (line, row - 1),
                true if line > 0 => (line - 1, usize::MAX),
                false if row + 1 < count => (line, row + 1),
                false if line + 1 < self.doc.lines() => (line + 1, 0),
                _ => return self.doc.go_lines(if n < 0 { -1 } else { 1 }, select),
            };
            let l = self.laid(to, usize::MAX, marks);
            let starts = rows(&l, m.wrap);
            let row = row.min(starts.len() - 1);
            let end = starts.get(row + 1).copied().unwrap_or(l.len());
            let first = l.get(starts[row]).map_or(0, |c| c.col);
            let at = l[starts[row]..end].iter().find(|c| c.col - first >= col).map(|c| c.at);
            let at = at.unwrap_or_else(|| if end < l.len() { l[end - 1].at } else { self.doc.line_end(to) });
            self.doc.put(at, if select { self.doc.from() } else { at });
        }
    }

    /// Where the caret at `at` is on the screen: its top left corner.
    pub fn point(&self, at: usize, m: &Metrics, marks: Option<&Marks>) -> Option<(i32, i32)> {
        let (line, row, col) = self.place(at, m, marks);
        if line < self.top || line - self.top > (m.text.h / m.row.max(1)) as usize + 1 {
            return None;
        }
        let y = m.text.y - self.off + (self.top..line).map(|l| self.height(l, m, marks)).sum::<i32>() + row as i32 * m.row;
        Some((m.text.x + (col as f32 * m.cell) as i32 - self.left, y))
    }

    pub fn draw(&self, c: &mut Canvas, mono: &mut Mono, m: &Metrics, marks: Option<&Marks>, look: Look) {
        let was = c.clip;
        let all = rect(m.gutter.x, m.text.y, m.text.right() - m.gutter.x, m.text.h);
        c.clip = was.and(all);
        c.fill(all, BG);
        let sel = self.doc.selected();
        let now = self.found().and_then(|s| s.exactly(sel.clone()));
        let block = self.doc.block();
        let mut open = self.code.open_at(self.top);
        let caret_line = self.doc.line_of(self.doc.at());
        let mut y = m.text.y - self.off;
        for line in self.top..self.doc.lines() {
            if y >= m.text.bottom() {
                break;
            }
            let l = self.cells(line, m, marks);
            let starts = rows(&l, m.wrap);
            let base = |y: i32| y + (m.row + m.size * 7 / 10) / 2;
            let here = line == caret_line && look.front;
            if here {
                c.fill(rect(all.x, y, all.w, m.row * starts.len() as i32), LINE);
            }
            c.clip = was.and(all);
            let number = alloc::format!("{}", line + 1);
            let ink = if here { TEXT } else { NUMBER };
            for (i, d) in number.chars().rev().enumerate() {
                let x = m.gutter.right() - ((i + 1) as f32 * m.cell) as i32 - m.cell as i32;
                mono.put(c, x, base(y), d, m.size, ink);
            }
            if self.doc.marked(line) {
                flag(c, m.gutter.x + m.cell as i32 / 2, y, m);
            }
            c.clip = was.and(m.text);
            let (parts, after) = self.code.parts(&self.doc, line, open);
            open = after;
            let mut part = parts.iter().peekable();
            let (start, end) = (self.doc.line_start(line), self.doc.line_end(line));
            // The rows of a block are each selected by themselves.
            let block = block.filter(|b| (b.lines().0..=b.lines().1).contains(&line));
            let sel = block.map_or(sel.clone(), |b| self.doc.block_part(&b, line));
            for (r, &from) in starts.iter().enumerate() {
                let to = starts.get(r + 1).copied().unwrap_or(l.len());
                let row = &l[from..to];
                let first = row.first().map_or(0, |c| c.col);
                let x = |col: usize| m.text.x + ((col - first) as f32 * m.cell) as i32 - self.left;
                let ry = y + r as i32 * m.row;
                // A block goes on past the line's end.
                let wide = l.last().map_or(0, |c| c.col + c.w);
                if let Some(b) = block.filter(|_| starts.len() == 1) {
                    let cols = b.columns();
                    if cols.end > wide {
                        let from = x(cols.start.max(wide));
                        c.fill(rect(from, ry, x(cols.end) - from, m.row), SELECTED);
                    }
                }
                for k in row {
                    while part.next_if(|p| p.0 <= k.at - start).is_some() {}
                    let (x0, x1) = (x(k.col), x(k.col + k.w));
                    if x1 <= m.text.x || x0 >= m.text.right() {
                        continue;
                    }
                    let struck = marks.is_some_and(|m| m.with.is_some());
                    let (mut paper, mut ink) = match k.kind {
                        Kind::Plain => (look.pair.filter(|p| k.at == p.0 || k.at == p.1).map(|_| PAIR), part.peek().map_or(Ink::Plain, |p| p.1).colour()),
                        Kind::Hit(_) if struck => (Some(OLD), OLD_INK),
                        Kind::Hit(n) if Some(n) == now => (Some(HIT_NOW), 0x14161C),
                        Kind::Hit(_) => (Some(HIT), TEXT),
                        Kind::New(_) => (Some(NEW), NEW_INK),
                    };
                    if sel.contains(&k.at) && k.kind == Kind::Plain {
                        (paper, ink) = (Some(SELECTED), 0xFFFFFF);
                    }
                    let b = rect(x0, ry, x1 - x0, m.row);
                    if let Some(p) = paper {
                        c.fill(if k.kind == Kind::Plain { b } else { rect(b.x, b.y + m.row / 14, b.w, m.row - m.row / 7) }, p);
                    }
                    if !k.c.is_whitespace() {
                        mono.put(c, x0, base(ry), k.c, m.size, ink);
                    }
                    if struck && let Kind::Hit(n) = k.kind {
                        c.fill(rect(b.x, base(ry) - m.size * 3 / 10, b.w, (m.size / 14).max(1)), OLD_INK);
                        if Some(n) == now {
                            let t = (m.size / 11).max(2);
                            c.fill(rect(b.x, b.y, b.w, t), HIT_NOW);
                            c.fill(rect(b.x, b.bottom() - t, b.w, t), HIT_NOW);
                        }
                    }
                }
                // The line end is selected too.
                if block.is_none() && r + 1 == starts.len() && sel.contains(&end) && sel.end > end {
                    let e = x(l.last().map_or(first, |c| c.col + c.w));
                    c.fill(rect(e, ry, (m.cell / 2.0) as i32, m.row), SELECTED);
                }
            }
            let carets = match block {
                Some(b) if look.caret => self.corner((line, b.at.1), m, marks),
                None if look.caret && line == caret_line => self.point(self.doc.at(), m, marks),
                _ => None,
            };
            if let Some((x, cy)) = carets {
                c.clip = was.and(all);
                c.fill(rect(x - 1, cy + m.row / 14, (m.size / 9).max(2), m.row - m.row / 7), ACCENT);
            }
            y += m.row * starts.len() as i32;
        }
        c.clip = was;
    }
}

/// A bookmark at the left of the numbers, in the row whose top is `y`.
fn flag(c: &mut Canvas, x: i32, y: i32, m: &Metrics) {
    let (w, h) = (m.size * 5 / 8, m.size * 4 / 5);
    let y = y + (m.row - h) / 2;
    c.fill(rect(x, y, w, h - w / 2), ACCENT);
    // The notch at its foot.
    for j in 0..w / 2 {
        let side = w / 2 - j;
        c.fill(rect(x, y + h - w / 2 + j, side, 1), ACCENT);
        c.fill(rect(x + w - side, y + h - w / 2 + j, side, 1), ACCENT);
    }
}

/// Where each row of a line begins (indexes into its letters): one row, or as many as it
/// takes with `wrap` columns in each, broken after a gap where there is one.
fn rows(l: &[Cell], wrap: Option<usize>) -> Vec<usize> {
    let mut starts = vec![0];
    let Some(cols) = wrap else { return starts };
    let (mut first, mut gap) = (0, None);
    for (i, c) in l.iter().enumerate() {
        let from = l[first].col;
        if c.col + c.w - from > cols && i > first {
            let next = gap.filter(|&g| g > first && g <= i).unwrap_or(i);
            starts.push(next);
            (first, gap) = (next, None);
        }
        if c.c.is_whitespace() {
            gap = Some(i + 1);
        }
    }
    starts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Coding, Ends};
    use crate::field::To;
    use crate::find::Query;

    fn tab(t: &str) -> Tab {
        Tab::new(Doc::new(t, Coding::Utf8, Ends::Unix), "a.txt".into(), String::new())
    }

    /// Letters 10 wide in rows 20 high, a window of 20 letters by 5 rows.
    fn metrics(wrap: bool) -> Metrics {
        Metrics { text: rect(100, 50, 200, 100), gutter: rect(0, 50, 100, 100), size: 16, row: 20, cell: 10.0, wrap: wrap.then_some(20) }
    }

    #[test]
    fn rows_break_after_gaps() {
        let t = tab("one two three four five six\n\nabcdefghijklmnopqrstuvwxyz");
        let r = |line| rows(&t.laid(line, usize::MAX, None), Some(20));
        assert_eq!((r(0), r(1), r(2)), (vec![0, 19], vec![0], vec![0, 20]));
    }

    #[test]
    fn points_and_places_agree() {
        for wrap in [false, true] {
            let m = metrics(wrap);
            let t = tab("one two three four five six\n\tx\n\nend");
            for at in 0..=t.doc.len() {
                let Some((x, y)) = t.point(at, &m, None) else { panic!("{at}") };
                if x < m.text.right() {
                    assert_eq!(t.at_point(x, y + 5, &m, None), at, "{at} {wrap}");
                }
            }
            assert_eq!(t.at_point(9999, 9999, &m, None), t.doc.len());
        }
    }

    #[test]
    fn scrolling_stops_at_both_ends() {
        let mut t = tab(&"line\n".repeat(50));
        let m = metrics(false);
        assert!(!t.scroll(-30, &m, None));
        assert!(t.scroll(30, &m, None));
        assert_eq!((t.top, t.off), (1, 10));
        t.scroll(99_999, &m, None);
        assert_eq!((t.top, t.off), (46, 0));
        assert!(!t.scroll(1, &m, None));
        t.doc.go(To::Top, false);
        t.show_caret(&m, None);
        assert_eq!((t.top, t.off), (0, 0));
        t.doc.go_lines(5, false);
        t.show_caret(&m, None);
        assert_eq!((t.top, t.off), (1, 0));
        t.doc.go_lines(30, false);
        t.show_caret(&m, None);
        assert!(t.top > 25 && t.top <= 35, "{}", t.top);
        // A short text doesn't scroll at all.
        let mut t = tab("a\nb");
        assert!(!t.scroll(50, &m, None));
    }

    #[test]
    fn up_and_down_by_rows() {
        let mut t = tab("one two three four five six\nab");
        let m = metrics(true);
        t.doc.put(4, 4);
        t.go_rows(1, false, &m, None);
        assert_eq!(t.doc.at(), 23);
        t.go_rows(1, false, &m, None);
        assert_eq!(t.doc.at(), 30);
        t.go_rows(-1, true, &m, None);
        assert_eq!((t.doc.at(), t.doc.from()), (21, 30));
    }

    #[test]
    fn new_text_shows_after_the_old() {
        let mut t = tab("a=1 b=2");
        let f = Finder::new(&Query { text: r"(\w)=(\d)".into(), regex: true, ..Default::default() }).unwrap();
        let mut s = Search::new("a=1 b=2".into(), 0..7);
        s.step(&f);
        t.search = Some(s);
        let with = Template::new("$2", true);
        let marks = Marks { finder: &f, with: Some(&with) };
        let l = t.laid(0, usize::MAX, Some(&marks));
        let shown: String = l.iter().map(|c| c.c).collect();
        assert_eq!(shown, "a=11 b=22");
        assert_eq!((l[3].kind, l[3].at, l[8].kind, l[4].kind), (Kind::New(0), 3, Kind::New(1), Kind::Plain));
        // The caret at the match's end is after the new text.
        let m = metrics(false);
        assert_eq!(t.point(3, &m, Some(&marks)), Some((140, 50)));
    }
}
