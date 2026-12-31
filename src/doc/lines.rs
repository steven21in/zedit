//! Work on whole lines (sort, remove duplicates), the case of letters, and bookmarks.

use super::*;
use alloc::collections::BTreeSet;
use core::cmp::Ordering;
use core::iter::Peekable;
use core::str::Chars;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case {
    Upper,
    Lower,
    /// Each Word Starts With A Capital.
    Title,
}

impl Case {
    fn of(self, t: &str) -> String {
        match self {
            Case::Upper => t.to_uppercase(),
            Case::Lower => t.to_lowercase(),
            Case::Title => {
                let mut out = String::with_capacity(t.len());
                let mut inside = false;
                for c in t.chars() {
                    if inside { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
                    inside = class(c) == 1;
                }
                out
            }
        }
    }
}

/// Pass a number: how many digits it has without zeros in front, and what starts with them.
fn number<'a>(i: &mut Peekable<Chars<'a>>) -> (usize, Peekable<Chars<'a>>) {
    while i.next_if_eq(&'0').is_some() {}
    let rest = i.clone();
    let mut n = 0;
    while i.next_if(char::is_ascii_digit).is_some() {
        n += 1;
    }
    (n, rest)
}

/// The order of names in Files: capitals don't matter, and numbers go by their value
/// ("photo 9" before "photo 10").
pub fn order(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let (Some(&c), Some(&d)) = (x.peek(), y.peek()) else {
            return x.peek().is_some().cmp(&y.peek().is_some()).then_with(|| a.cmp(b));
        };
        if c.is_ascii_digit() && d.is_ascii_digit() {
            let ((n, r), (m, s)) = (number(&mut x), number(&mut y));
            let o = n.cmp(&m).then_with(|| r.take(n).cmp(s.take(m)));
            if o != Ordering::Equal {
                return o;
            }
            continue;
        }
        let o = c.to_lowercase().cmp(d.to_lowercase());
        if o != Ordering::Equal {
            return o;
        }
        (x.next(), y.next());
    }
}

impl Doc {
    /// The lines selected (first and last), or all of them.
    fn chosen_lines(&self) -> (usize, usize) {
        let sel = self.selected();
        let (a, mut b) = match self.block {
            Some(b) => b.lines(),
            None => (self.line_of(sel.start), self.line_of(sel.end)),
        };
        // A last line of which nothing is selected doesn't count.
        if self.block.is_none() && b > a && sel.end == self.line_start(b) {
            b -= 1;
        }
        if a < b {
            return (a, b);
        }
        // (The empty line after the last line end stays there.)
        let last = self.lines() - 1;
        (0, if last > 0 && self.line(last).is_none() { last - 1 } else { last })
    }

    /// Put lines `a` to `b` in the order `pick` gives them: numbers of them, all or some.
    /// Returns how many lines there were and are, or None if nothing changed.
    fn arrange(&mut self, pick: impl FnOnce(&[&str]) -> Vec<usize>) -> Option<(usize, usize)> {
        let (a, b) = self.chosen_lines();
        let r = self.line_start(a)..self.line_end(b);
        let old = self.part(r.clone());
        // (Of a file with both kinds of line ends, each stays in its place.)
        let mut returns = Vec::new();
        let lines: Vec<&str> = old
            .split('\n')
            .map(|l| {
                let t = l.strip_suffix('\r').filter(|_| self.ends == Ends::Mixed);
                returns.push(t.is_some());
                t.unwrap_or(l)
            })
            .collect();
        let new = pick(&lines);
        if new.len() == lines.len() && new.iter().enumerate().all(|(i, n)| i == *n || lines[i] == lines[*n]) {
            return None;
        }
        let mut t = String::with_capacity(old.len());
        for (i, n) in new.iter().enumerate() {
            if i > 0 {
                t.push_str(if returns[i - 1] { "\r\n" } else { "\n" });
            }
            t.push_str(lines[*n]);
        }
        // A bookmark goes with its line.
        let mut marks: Vec<usize> = new.iter().enumerate().filter(|(_, n)| self.marked(a + **n)).map(|(i, _)| a + i).collect();
        let whole = self.selected().is_empty();
        let counts = (lines.len(), new.len());
        self.change(r.clone(), &t, Run::Other);
        self.marks.retain(|m| *m < a || *m >= a + counts.1);
        self.marks.append(&mut marks);
        self.marks.sort_unstable();
        if whole { self.put(r.start, r.start) } else { self.put(r.start + t.len(), r.start) }
        Some(counts)
    }

    /// Sort the lines selected, or all. By a column: what is in the block decides.
    pub fn sort(&mut self, down: bool) -> Option<(usize, usize)> {
        let keys: Option<Vec<String>> = self.block.filter(|b| !b.columns().is_empty() && b.at.0 != b.from.0).map(|b| {
            let (first, last) = b.lines();
            (first..=last).map(|l| self.part(self.block_part(&b, l))).collect()
        });
        self.arrange(|lines| {
            let mut v: Vec<usize> = (0..lines.len()).collect();
            v.sort_by(|&x, &y| {
                let o = match &keys {
                    Some(k) => order(&k[x], &k[y]),
                    None => order(lines[x], lines[y]),
                };
                if down { o.reverse() } else { o }
            });
            v
        })
    }

    /// Of lines that are the same, only the first stays.
    pub fn remove_doubles(&mut self) -> Option<(usize, usize)> {
        self.arrange(|lines| {
            let mut seen = BTreeSet::new();
            (0..lines.len()).filter(|&i| seen.insert(lines[i])).collect()
        })
    }

    /// Change the letters selected, or the word at the caret.
    pub fn recase(&mut self, to: Case) {
        if let Some(b) = self.block {
            let (first, last) = b.lines();
            let new: Vec<String> = (first..=last).map(|l| to.of(&self.part(self.block_part(&b, l)))).collect();
            self.block_put(b, |n| &new[n], Run::Other);
            return self.set_block(b);
        }
        let sel = self.selected();
        let r = if sel.is_empty() { self.word(self.at) } else { sel.clone() };
        let (old, at) = (self.part(r.clone()), self.at);
        let new = to.of(&old);
        if new != old {
            self.change(r.clone(), &new, Run::Other);
            if sel.is_empty() { self.put(at, at) } else { self.put(r.start + new.len(), r.start) }
        }
    }

    // ---- bookmarks ----

    pub fn marks(&self) -> &[usize] {
        &self.marks
    }

    pub fn marked(&self, line: usize) -> bool {
        self.marks.binary_search(&line).is_ok()
    }

    pub fn toggle_mark(&mut self, line: usize) {
        match self.marks.binary_search(&line) {
            Ok(i) => {
                self.marks.remove(i);
            }
            Err(i) => self.marks.insert(i, line),
        }
    }

    pub fn clear_marks(&mut self) {
        self.marks.clear();
    }

    /// To the next bookmark, or the one before; round the end. False: there is none.
    pub fn go_mark(&mut self, back: bool) -> bool {
        let line = self.line_of(self.at);
        let m = &self.marks;
        let to = if back { m.iter().rev().find(|m| **m < line).or(m.last()) } else { m.iter().find(|m| **m > line).or(m.first()) };
        let Some(&to) = to else { return false };
        let at = self.line_start(to);
        self.put(at, at);
        true
    }

    /// Keep the bookmarks on their lines: from line `a` on, `gone` line ends were taken out
    /// and `new` put in. `start`: the change began at the start of line a; `whole`: with
    /// whole lines only.
    pub(super) fn move_marks(&mut self, a: usize, gone: usize, new: usize, start: bool, whole: bool) {
        if gone == new {
            return;
        }
        self.marks.retain_mut(|m| match *m {
            m if m < a => true,
            _ if *m == a && !(start && whole) => true,
            // Lines put in before this one, or taken out with it.
            _ if *m < a + gone => false,
            _ => {
                *m = *m - gone + new;
                true
            }
        });
        self.marks.dedup();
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

    #[test]
    fn sorting() {
        let mut d = doc("photo 10\nPhoto 9\napple\n\nphoto 010\n");
        assert_eq!(d.sort(false), Some((5, 5)));
        assert_eq!(all(&d), "\napple\nPhoto 9\nphoto 010\nphoto 10\n");
        assert_eq!(d.sort(false), None);
        d.sort(true);
        assert_eq!(all(&d), "photo 10\nphoto 010\nPhoto 9\napple\n\n");
        d.undo(false);
        d.undo(false);
        assert!(!d.dirty());
        // Only the lines selected; the last of them has nothing selected in it.
        let mut d = doc("c\nb\na\n0");
        d.put(4, 0);
        d.sort(false);
        assert_eq!((all(&d).as_str(), d.selected()), ("b\nc\na\n0", 0..3));
        // By what is in a column.
        let mut d = doc("a 3\nb 1\nc 2\nd 0");
        d.set_block(Block { from: (0, 2), at: (2, 3) });
        d.sort(false);
        assert_eq!(all(&d), "b 1\nc 2\na 3\nd 0");
        // The order holds for any three (what sorting needs), here for a few odd ones.
        let odd = ["", "0", "00", "1", "01", "a", "A", "a1", "a01", "a1b", "a10", "\u{e9}", "z"];
        for x in odd {
            for y in odd {
                assert_eq!(order(x, y), order(y, x).reverse(), "{x} {y}");
                for z in odd {
                    assert!(!(order(x, y).is_lt() && order(y, z).is_lt()) || order(x, z).is_lt(), "{x} {y} {z}");
                }
            }
        }
    }

    #[test]
    fn doubles_and_mixed_ends() {
        let mut d = doc("b\na\nb\na\nc");
        assert_eq!(d.remove_doubles(), Some((5, 3)));
        assert_eq!(all(&d), "b\na\nc");
        assert_eq!(d.remove_doubles(), None);
        let mut d = Doc::open(b"b\r\na\nb".to_vec()).unwrap();
        d.sort(false);
        assert_eq!(d.bytes(), b"a\r\nb\nb");
        d.remove_doubles();
        assert_eq!(d.bytes(), b"a\r\nb");
    }

    #[test]
    fn case() {
        let mut d = doc("it's gr\u{fc}n\nab cd\nef gh");
        d.put(2, 2);
        d.recase(Case::Upper);
        assert_eq!((all(&d).as_str(), d.at()), ("IT'S gr\u{fc}n\nab cd\nef gh", 2));
        d.put(10, 0);
        d.recase(Case::Title);
        assert_eq!((all(&d).as_str(), d.selected()), ("It's Gr\u{fc}n\nab cd\nef gh", 0..10));
        d.set_block(Block { from: (1, 1), at: (2, 4) });
        d.recase(Case::Upper);
        assert_eq!(all(&d), "It's Gr\u{fc}n\naB Cd\neF Gh");
    }

    #[test]
    fn bookmarks_stay_on_their_lines() {
        let mut d = doc("0\n1\n2\n3\n4\n5");
        [1, 3, 5].iter().for_each(|l| d.toggle_mark(*l));
        // A new line before the first of them; one after its start stays.
        d.put(2, 2);
        d.enter();
        assert_eq!(d.marks(), [2, 4, 6]);
        d.put(4, 4);
        d.enter();
        assert_eq!(d.marks(), [2, 5, 7]);
        d.undo(false);
        d.undo(false);
        assert_eq!((all(&d).as_str(), d.marks()), ("0\n1\n2\n3\n4\n5", [1, 3, 5].as_slice()));
        // Lines taken out go with theirs, others move up.
        d.put(8, 6);
        d.insert_text("");
        assert_eq!((all(&d).as_str(), d.marks()), ("0\n1\n2\n4\n5", [1, 4].as_slice()));
        d.sort(true);
        assert_eq!((all(&d).as_str(), d.marks()), ("5\n4\n2\n1\n0", [0, 3].as_slice()));
        assert!(d.go_mark(false));
        assert_eq!(d.line_of(d.at()), 3);
        d.go_mark(false);
        assert_eq!(d.at(), 0);
        d.go_mark(true);
        assert_eq!(d.line_of(d.at()), 3);
        d.clear_marks();
        assert!(!d.go_mark(true));
    }
}
