//! Column selection: a block of the same columns in many lines, and edits made in all of
//! them at once, as one step to undo.

use super::*;

/// Two corners of the block, as (line, column). A column may lie past the end of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    /// Where the caret is.
    pub at: (usize, usize),
    pub from: (usize, usize),
}

impl Block {
    /// First and last line.
    pub fn lines(&self) -> (usize, usize) {
        (self.at.0.min(self.from.0), self.at.0.max(self.from.0))
    }

    pub fn columns(&self) -> Range<usize> {
        self.at.1.min(self.from.1)..self.at.1.max(self.from.1)
    }
}

impl Doc {
    pub fn block(&self) -> Option<Block> {
        self.block
    }

    /// Select a block. (`put` and every other edit end it.)
    pub fn set_block(&mut self, mut b: Block) {
        let last = self.lines() - 1;
        (b.at.0, b.from.0) = (b.at.0.min(last), b.from.0.min(last));
        let at = self.at_column(b.at.0, b.at.1);
        self.put(at, at);
        self.block = Some(b);
    }

    /// Is anything selected, in a block or not?
    pub fn has_selected(&self) -> bool {
        self.at != self.from || self.block.is_some_and(|b| !b.columns().is_empty())
    }

    /// The part of `line` that is in the block.
    pub fn block_part(&self, b: &Block, line: usize) -> Range<usize> {
        let c = b.columns();
        self.at_column(line, c.start)..self.at_column(line, c.end)
    }

    /// What is selected, to copy: a block's rows are lines.
    pub fn selected_text(&self) -> String {
        let Some(b) = self.block else { return self.part(self.selected()) };
        let (first, last) = b.lines();
        let mut out = String::new();
        for l in first..=last {
            if l > first {
                out.push('\n');
            }
            out.push_str(&self.part(self.block_part(&b, l)));
        }
        out
    }

    /// The block now, or one from what is selected.
    fn as_block(&self) -> Block {
        self.block.unwrap_or_else(|| {
            let place = |at| (self.line_of(at), self.column(at));
            Block { at: place(self.at), from: place(self.from) }
        })
    }

    /// Alt+Shift+arrow: the caret's corner moves.
    pub fn block_go(&mut self, to: To) {
        let mut b = self.as_block();
        let (line, col) = b.at;
        b.at = match to {
            To::Left => (line, col.saturating_sub(1)),
            To::Right => (line, col + 1),
            To::Home => (line, 0),
            // As far as the longest of the lines.
            To::End => {
                let (first, last) = b.lines();
                (line, (first..=last).map(|l| self.column(self.line_end(l))).max().unwrap_or(0))
            }
            To::Top => (0, col),
            To::Bottom => (self.lines() - 1, col),
            To::WordLeft | To::WordRight => {
                let at = self.find(to);
                let at = at.clamp(self.line_start(line), self.line_end(line));
                (line, self.column(at))
            }
        };
        self.set_block(b);
    }

    pub fn block_lines(&mut self, n: isize) {
        let mut b = self.as_block();
        b.at.0 = b.at.0.saturating_add_signed(n);
        self.set_block(b);
    }

    /// Put `with(n)` in row n in place of columns `cols`, from line `first` on, `rows` lines
    /// (more than there are: new ones come at the end). Lines that end before the block get
    /// spaces up to it, if something is to go there.
    fn put_rows<'a>(&mut self, first: usize, rows: usize, cols: Range<usize>, with: impl Fn(usize) -> &'a str, run: Run) {
        let there = (first + rows).min(self.lines());
        let cut = Block { at: (first, cols.start), from: (first, cols.end) };
        let r = self.line_start(first)..self.line_end(there - 1);
        let mut new = String::with_capacity(r.len() + rows * 8);
        for n in 0..rows {
            let (line, text) = (first + n, with(n));
            let part = if line < there { self.block_part(&cut, line) } else { self.len()..self.len() };
            if line < there {
                new.push_str(&self.part(self.line_start(line)..part.start));
            }
            if !text.is_empty() {
                let wide = if line < there { self.column(self.line_end(line)) } else { 0 };
                new.extend(core::iter::repeat_n(' ', cols.start.saturating_sub(wide)));
                new.push_str(text);
            }
            if line < there {
                new.push_str(&self.part(part.end..self.line_end(line)));
            }
            if n + 1 < rows {
                // (Its own line end: a file can have both kinds.)
                new.push_str(&if line + 1 < there { self.part(self.line_end(line)..self.line_start(line + 1)) } else { String::from("\n") });
            }
        }
        self.change(r, &new, run);
    }

    /// `with(n)` in each row of the block; the caret goes on after it in every row.
    pub(super) fn block_put<'a>(&mut self, b: Block, with: impl Fn(usize) -> &'a str, run: Run) {
        let ((first, last), cols) = (b.lines(), b.columns());
        let col = with(b.at.0 - first).chars().fold(cols.start, |n, c| n + cells(c, n, TAB));
        self.put_rows(first, last - first + 1, cols, with, run);
        let run = self.run;
        self.set_block(Block { at: (b.at.0, col), from: (b.from.0, col) });
        self.run = run;
    }

    /// Remove what is in the block, or a letter in every row beside it.
    pub(super) fn block_remove(&mut self, b: Block, to: To) {
        if !b.columns().is_empty() {
            return self.block_put(b, |_| "", Run::Other);
        }
        let ((first, last), col) = (b.lines(), b.at.1);
        let back = matches!(to, To::Left | To::WordLeft | To::Home | To::Top);
        let r = self.line_start(first)..self.line_end(last);
        let (mut new, mut by, mut from) = (String::with_capacity(r.len()), 0, r.start);
        for line in first..=last {
            let (start, end) = (self.line_start(line), self.line_end(line));
            let at = self.at_column(line, col);
            // A row that ends before the block has nothing there.
            if self.column(at) < col {
                continue;
            }
            let near = |r: Range<usize>| self.text.byte_slice(r);
            let c = if back { near(start..at).chars().next_back() } else { near(at..end).chars().next() };
            let Some(c) = c else { continue };
            let gone = if back { at - c.len_utf8()..at } else { at..at + c.len_utf8() };
            by = by.max(if back { col - self.column(gone.start) } else { 0 });
            new.push_str(&self.part(from..gone.start));
            from = gone.end;
        }
        new.push_str(&self.part(from..r.end));
        if new.len() == r.len() {
            return;
        }
        self.change(r, &new, Run::Removing);
        self.set_block(Block { at: (b.at.0, col - by), from: (b.from.0, col - by) });
        self.run = Run::Removing;
    }

    /// Paste into the block: one line goes into every row, more go row by row.
    pub(super) fn block_paste(&mut self, b: Block, t: &str) {
        let t = t.strip_suffix('\n').unwrap_or(t);
        let rows: Vec<&str> = t.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
        let (first, last) = b.lines();
        match rows.len() {
            1 => self.block_put(b, |_| rows[0], Run::Other),
            n if first == last => {
                let col = b.columns().start;
                self.put_rows(first, n, b.columns(), |n| rows[n], Run::Other);
                let at = self.at_column(first, col);
                self.put(at, at);
            }
            _ => self.block_put(b, |n| rows.get(n).copied().unwrap_or(""), Run::Other),
        }
    }

    /// Paste what was copied from a block as a block again: row by row from the caret down.
    pub fn insert_block(&mut self, t: &str) {
        let b = match self.block {
            Some(b) => b,
            None => {
                let sel = self.selected();
                if !sel.is_empty() {
                    self.change(sel, "", Run::Other);
                }
                self.as_block()
            }
        };
        self.block_paste(b, t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(t: &str) -> Doc {
        Doc::new(t, Coding::Utf8, Ends::Unix)
    }

    fn all(d: &Doc) -> String {
        d.part(0..d.len())
    }

    fn block(d: &mut Doc, from: (usize, usize), at: (usize, usize)) {
        d.set_block(Block { from, at });
    }

    #[test]
    fn the_same_edit_on_a_hundred_lines() {
        let before: String = (0..100).map(|i| alloc::format!("name{i:02} = {i}\n")).collect();
        let mut d = doc(&before);
        block(&mut d, (0, 0), (99, 4));
        "photo".chars().for_each(|c| d.insert(c));
        d.remove(To::Left);
        d.insert('_');
        let want: String = (0..100).map(|i| alloc::format!("phot_{i:02} = {i}\n")).collect();
        assert_eq!(all(&d), want);
        while d.can_undo() {
            d.undo(false);
        }
        assert_eq!((all(&d), d.dirty()), (before, false));
        // Undo brings the block back too.
        assert_eq!(d.block(), Some(Block { from: (0, 0), at: (99, 4) }));
    }

    #[test]
    fn short_lines_are_filled_only_where_something_goes() {
        let mut d = doc("abcdef\nab\n\nabcdef");
        block(&mut d, (0, 4), (3, 5));
        assert_eq!(d.selected_text(), "e\n\n\ne");
        d.remove(To::Right);
        assert_eq!(all(&d), "abcdf\nab\n\nabcdf");
        d.remove(To::Right);
        assert_eq!(all(&d), "abcd\nab\n\nabcd");
        d.insert('|');
        assert_eq!(all(&d), "abcd|\nab  |\n    |\nabcd|");
        d.remove(To::Left);
        d.remove(To::Left);
        assert_eq!(all(&d), "abc\nab \n   \nabc");
        d.put(0, 0);
        assert_eq!(d.block(), None);
    }

    #[test]
    fn pasting_rows() {
        let mut d = doc("a1\nb2\nc3");
        block(&mut d, (0, 0), (2, 1));
        let t = d.selected_text();
        assert_eq!(t, "a\nb\nc");
        d.put(8, 8);
        d.insert_block(&t);
        // From the caret down, with new lines where there were none.
        assert_eq!(all(&d), "a1\nb2\nc3a\n  b\n  c");
        d.undo(false);
        // One line goes into every row; as many as there are rows go one by one.
        block(&mut d, (0, 1), (2, 1));
        d.insert_text("--");
        assert_eq!(all(&d), "a--1\nb--2\nc--3");
        block(&mut d, (0, 1), (2, 3));
        d.insert_text("x\nyy\nz\n");
        assert_eq!(all(&d), "ax1\nbyy2\ncz3");
        // Mixed line ends stay as they were.
        let mut d = Doc::open(b"a\r\nb\nc".to_vec()).unwrap();
        block(&mut d, (0, 0), (2, 0));
        d.insert('-');
        assert_eq!(d.bytes(), b"-a\r\n-b\n-c");
    }

    #[test]
    fn tabs_and_moving() {
        let mut d = doc("\tone\n    two\nx");
        d.put(1, 1);
        d.block_lines(1);
        d.block_go(To::End);
        assert_eq!((d.block().unwrap(), d.selected_text().as_str()), (Block { from: (0, 4), at: (1, 7) }, "one\ntwo"));
        d.block_lines(9);
        d.block_go(To::Home);
        d.block_go(To::Right);
        d.block_go(To::Left);
        assert_eq!(d.block().unwrap().at, (2, 0));
        assert!(d.has_selected());
        d.block_lines(-9);
        assert_eq!(d.block().unwrap().at, (0, 0));
    }
}
