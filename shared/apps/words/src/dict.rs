//! The words in WORDS.BIN: a tree of letters (its form is in tools/mkwords.py), looked
//! through for what was typed, what starts with it, and what is a slip or two away.
//!
//! How often a word is used and how much a slip costs are both in sixths of a doubling:
//! a slip that costs 48 makes a word 2^8 times less likely.

use crate::learned::Learned;
use alloc::collections::BinaryHeap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

const CAPITAL: u32 = 0x04_0000;
const FORM: u32 = 0x08_0000;
const NEVER: u32 = 0x10_0000;
const LAST: u8 = 0x20;
const PARENT: u8 = 0x40;

/// Longest word looked for.
const LONGEST: usize = 24;

#[derive(Clone, Copy)]
pub struct Dict<'a> {
    nodes: &'a [u8],
    forms: &'a [u8],
    firsts: &'a [u8],
    pairs: &'a [u8],
}

#[derive(Clone, Copy)]
struct Node {
    letter: u8,
    last: bool,
    parent: bool,
    /// How often its word is used (0: no word ends here), and the most of those under it.
    usage: i32,
    best: i32,
    child: u32,
    flags: u32,
}

/// A word close to what was typed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    pub text: String,
    pub usage: i32,
    pub cost: i32,
    pub score: i32,
    /// It goes on after what was typed.
    pub longer: bool,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(u32::MAX, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn number(c: u8) -> u8 {
    if c == b'\'' { 26 } else { c.wrapping_sub(b'a') }
}

fn letter(n: u8) -> char {
    if n == 26 { '\'' } else { (b'a' + n) as char }
}

/// Where each key is, in half keys (a row is two).
const KEYS: [(i8, i8); 26] = {
    let mut k = [(0, 0); 26];
    let rows: [(&[u8], i8); 3] = [(b"qwertyuiop", 0), (b"asdfghjkl", 1), (b"zxcvbnm", 3)];
    let mut r = 0;
    while r < 3 {
        let mut i = 0;
        while i < rows[r].0.len() {
            k[(rows[r].0[i] - b'a') as usize] = (i as i8 * 2 + rows[r].1, r as i8 * 2);
            i += 1;
        }
        r += 1;
    }
    k
};

/// `typed` for `meant`.
fn swap_cost(typed: u8, meant: u8) -> i32 {
    if typed == meant {
        return 0;
    }
    if typed > 25 || meant > 25 {
        return 70;
    }
    let (a, b) = (KEYS[typed as usize], KEYS[meant as usize]);
    let (dx, dy) = ((a.0 - b.0) as i32, (a.1 - b.1) as i32);
    let vowel = |c: u8| matches!(c, 0 | 4 | 8 | 14 | 20 | 24);
    match dx * dx + dy * dy {
        0..=5 => 40,
        _ if vowel(typed) && vowel(meant) => 48,
        6..=16 => 66,
        _ => 80,
    }
}

/// `meant` was left out after `before`.
fn missing_cost(meant: u8, before: Option<u8>) -> i32 {
    match meant {
        26 => 6,
        m if Some(m) == before => 30,
        _ => 50,
    }
}

/// `typed` is one too many after `before`.
fn extra_cost(typed: u8, before: Option<u8>) -> i32 {
    match before {
        _ if typed == 26 => 20,
        Some(b) if b == typed => 28,
        Some(b) if swap_cost(typed, b) == 40 => 44,
        _ => 58,
    }
}

const TURNED: i32 = 40;
/// A slip in the first letter is rarer.
const FIRST: i32 = 18;
/// For each letter a longer word still needs, and for being longer at all.
const LONGER: (i32, i32) = (1, 8);
/// Used about this often: a word of the person's own.
const OWN: i32 = 140;
/// A word this person typed after the one before.
const FOLLOWS: i32 = 26;
/// All the words that were counted, about 2^40.
const ALL: i32 = 240;

type Row = [i32; LONGEST + 1];

/// The next row of costs: how far the first `k` letters of `typed` are from the letters down
/// to `c`. `up` is the row above, `up2` the one above that, `prev` the letter above.
fn next_row(typed: &[u8], c: u8, prev: Option<u8>, up: &Row, up2: &Row) -> Row {
    let mut row = [i32::MAX / 2; LONGEST + 1];
    let first = if prev.is_none() { FIRST } else { 0 };
    row[0] = up[0] + missing_cost(c, prev) + first;
    for k in 1..=typed.len() {
        let t = typed[k - 1];
        let swap = up[k - 1] + swap_cost(t, c) + if t == c { 0 } else { first };
        let left_out = up[k] + missing_cost(c, prev);
        let extra = row[k - 1] + extra_cost(t, if k > 1 { Some(typed[k - 2]) } else { None });
        let mut v = swap.min(left_out).min(extra);
        if k > 1 && prev == Some(t) && typed[k - 2] == c && t != c {
            v = v.min(up2[k - 2] + TURNED);
        }
        row[k] = v;
    }
    row
}

fn first_row(typed: &[u8]) -> Row {
    let mut row = [i32::MAX / 2; LONGEST + 1];
    row[0] = 0;
    for k in 1..=typed.len() {
        row[k] = row[k - 1] + extra_cost(typed[k - 1], if k > 1 { Some(typed[k - 2]) } else { None }) + if k == 1 { FIRST } else { 0 };
    }
    row
}

struct Search<'s> {
    typed: &'s [u8],
    /// The most a whole word may cost, and one that goes on.
    limit: i32,
    longer: i32,
    /// Node, cost, longer by.
    found: Vec<(u32, i32, i32)>,
}

impl<'a> Dict<'a> {
    pub fn new(d: &'a [u8]) -> Option<Dict<'a>> {
        if d.get(..8)? != b"LZWORDS1" || d.len() < 24 {
            return None;
        }
        let n = |k: usize| u32_at(d, 8 + 4 * k) as usize;
        let (mut at, mut parts) = (24, [&d[..0]; 4]);
        for (k, size) in [6, 20, 8, 4].into_iter().enumerate() {
            let end = n(k).checked_mul(size)?.checked_add(at)?;
            parts[k] = d.get(at..end)?;
            at = end;
        }
        let [nodes, forms, firsts, pairs] = parts;
        (!nodes.is_empty()).then_some(Dict { nodes, forms, firsts, pairs })
    }

    fn node(&self, k: u32) -> Option<Node> {
        let b = self.nodes.get(k as usize * 6..k as usize * 6 + 6)?;
        let c = u32::from_le_bytes([b[3], b[4], b[5], 0]);
        Some(Node { letter: b[0] & 31, last: b[0] & LAST != 0, parent: b[0] & PARENT != 0, usage: b[1] as i32, best: b[2] as i32, child: c & 0x3_FFFF, flags: c & !0x3_FFFF })
    }

    /// The nodes from `k` to the last of its siblings.
    fn siblings(&self, k: u32) -> impl Iterator<Item = (u32, Node)> + '_ {
        let mut next = Some(k);
        core::iter::from_fn(move || {
            let k = next.take()?;
            let n = self.node(k)?;
            next = (!n.last).then_some(k + 1);
            Some((k, n))
        })
    }

    /// The node `low` ends at.
    fn place(&self, low: &str) -> Option<(u32, Node)> {
        let (mut at, mut found) = (Some(0), None);
        for b in low.bytes() {
            let f = self.siblings(at?).find(|n| n.1.letter == number(b))?;
            at = f.1.parent.then_some(f.1.child);
            found = Some(f);
        }
        found
    }

    fn entry(&self, low: &str) -> Option<Node> {
        self.place(low).map(|p| p.1).filter(|n| n.usage > 0)
    }

    /// Is `low` a word, or one with 's?
    pub fn right(&self, low: &str) -> bool {
        self.entry(low).is_some() || low.strip_suffix("'s").or(low.strip_suffix("s'")).is_some_and(|l| self.entry(l).is_some())
    }

    /// The same, but not a name or the like that was typed without its capital.
    pub fn plain(&self, low: &str) -> bool {
        let plain = |l: &str| self.entry(l).is_some_and(|n| n.flags & (CAPITAL | FORM) == 0);
        plain(low) || low.strip_suffix("'s").or(low.strip_suffix("s'")).is_some_and(plain)
    }

    pub fn never(&self, low: &str) -> bool {
        self.entry(low).is_some_and(|n| n.flags & NEVER != 0)
    }

    /// The letters down to node `k`, as the word is written.
    fn word(&self, k: u32) -> String {
        let mut low: Vec<u8> = Vec::new();
        let (mut at, mut top) = (k, self.siblings(0).count() as u32);
        top = top.max(1);
        while let Some(n) = self.node(at) {
            low.push(n.letter);
            if at < top || low.len() > LONGEST {
                break;
            }
            // Its parent is the last node whose children start at or before it.
            let (mut a, mut b) = (0, at);
            while b - a > 1 {
                let m = (a + b) / 2;
                if self.node(m).is_some_and(|n| n.child <= at) { a = m } else { b = m }
            }
            // (Nodes without children point to where the next one's start.)
            while a > 0 && self.node(a).is_some_and(|n| !n.parent) {
                a -= 1;
            }
            at = a;
        }
        let w: String = low.iter().rev().map(|n| letter(*n)).collect();
        let flags = self.node(k).map_or(0, |n| n.flags);
        if flags & FORM != 0
            && let Some(t) = self.form(k)
        {
            return t;
        }
        if flags & CAPITAL != 0 { w[..1].to_ascii_uppercase() + &w[1..] } else { w }
    }

    fn form(&self, k: u32) -> Option<String> {
        let (mut a, mut b) = (0, self.forms.len() / 20);
        while a < b {
            let m = (a + b) / 2;
            match u32_at(self.forms, m * 20) {
                n if n == k => {
                    let t = &self.forms[m * 20 + 4..m * 20 + 20];
                    return Some(String::from_utf8_lossy(t).trim_end_matches('\0').to_string());
                }
                n if n < k => a = m + 1,
                _ => b = m,
            }
        }
        None
    }

    /// The nodes that follow node `k`, best first, and how often.
    fn followers(&self, k: u32) -> impl Iterator<Item = (u32, u8)> + '_ {
        let (mut a, mut b) = (0, (self.firsts.len() / 8).saturating_sub(1));
        while a < b {
            let m = (a + b) / 2;
            if u32_at(self.firsts, m * 8) < k { a = m + 1 } else { b = m }
        }
        let here = u32_at(self.firsts, a * 8) == k;
        let r = if here { u32_at(self.firsts, a * 8 + 4) as usize..u32_at(self.firsts, a * 8 + 12) as usize } else { 0..0 };
        r.map_while(|p| self.pairs.get(p * 4..p * 4 + 4)).map(|b| (u32::from_le_bytes([b[0], b[1], b[2], 0]), b[3]))
    }

    /// The words that most often follow `low`.
    pub fn after(&self, low: &str) -> Vec<String> {
        self.place(low).map_or(Vec::new(), |(k, _)| self.followers(k).take(crate::OFFERS).map(|p| self.word(p.0)).collect())
    }

    /// The words close to `low` that are most likely meant after `before`, best first.
    pub fn close(&self, low: &str, before: Option<&str>, own: &Learned) -> Vec<Found> {
        if low.is_empty() || low.len() > LONGEST {
            return Vec::new();
        }
        let typed: Vec<u8> = low.bytes().map(number).collect();
        let n = typed.len();
        let mut s = Search { typed: &typed, limit: [0, 0, 42, 60, 80, 90, 110, 120, 125][n.min(8)], longer: [0, 0, 6, 6, 44, 50, 56][n.min(6)], found: Vec::new() };
        let row = first_row(&typed);
        self.walk(&mut s, 0, None, &row, &row, 0);
        // How much likelier each is after `before` than anywhere (of `ALL` words counted).
        let next: Vec<(u32, i32)> = before.and_then(|b| self.place(b)).map_or(Vec::new(), |(k, b)| {
            self.followers(k).filter_map(|(w, n)| Some((w, (ALL + n as i32 - b.usage - self.node(w)?.usage).clamp(6, 45)))).collect()
        });
        let bonus = |w: &str| before.map_or(0, |b| match own.pair(b, w) {
            0 => 0,
            n => FOLLOWS + 6 * n.ilog2() as i32,
        });
        // (What often follows and starts like this, though it is not among the most used.)
        for &(k, _) in &next {
            let w = self.word(k);
            if w.len() > n && w.as_bytes()[..n].eq_ignore_ascii_case(low.as_bytes()) && !s.found.iter().any(|f| f.0 == k) {
                s.found.push((k, 0, (w.len() - n) as i32));
            }
        }
        let mut out: Vec<Found> = Vec::new();
        let mut add = |f: Found| match out.iter_mut().find(|o| o.text == f.text) {
            Some(o) if o.score >= f.score => {}
            Some(o) => *o = f,
            None => out.push(f),
        };
        // The likeliest by the tree alone; only those are written out.
        let mut all: Vec<(i32, u32, i32, i32, i32)> = s.found.iter().filter_map(|&(k, cost, more)| {
            let u = self.node(k)?.usage;
            let score = u - cost - if more > 0 { LONGER.1 + more * LONGER.0 } else { 0 } + next.iter().find(|w| w.0 == k).map_or(0, |w| w.1);
            Some((score, k, cost, more, u))
        }).collect();
        all.sort_unstable_by_key(|a| core::cmp::Reverse(a.0));
        for (score, k, cost, more, usage) in all.into_iter().take(12) {
            let text = self.word(k);
            let extra = bonus(&text.to_ascii_lowercase());
            add(Found { text, usage, cost, score: score + extra, longer: more > 0 });
        }
        for (w, written, times) in own.words() {
            let usage = OWN + 6 * times.ilog2() as i32;
            let more = w.len().saturating_sub(n) as i32;
            if more > 0 && w.starts_with(low) {
                add(Found { text: written.into(), usage, cost: 0, score: usage - LONGER.1 - more * LONGER.0 + bonus(w), longer: true });
            } else if w.len().abs_diff(n) <= 2 {
                let cost = distance(&typed, w);
                if cost <= s.limit {
                    add(Found { text: written.into(), usage, cost, score: usage - cost + bonus(w), longer: false });
                }
            }
        }
        // Two words without the space between them.
        for k in 1..n {
            if let (Some((a, x)), Some((b, y))) = (self.place(&low[..k]), self.place(&low[k..]))
                && x.usage > 0 && y.usage > 0 && (x.flags | y.flags) & NEVER == 0
                && let Some(p) = self.followers(a).find(|p| p.0 == b)
            {
                let usage = p.1 as i32;
                let text = self.word(a) + " " + &self.word(b);
                add(Found { text, usage, cost: 50, score: usage - 50, longer: false });
            }
        }
        out.sort_by_key(|f| core::cmp::Reverse(f.score));
        out
    }

    fn walk(&self, s: &mut Search, first: u32, prev: Option<u8>, up: &Row, up2: &Row, depth: usize) {
        let n = s.typed.len();
        for (k, node) in self.siblings(first) {
            let row = next_row(s.typed, node.letter, prev, up, up2);
            let cost = row[n];
            if node.usage > 0 && node.flags & NEVER == 0 && cost <= s.limit {
                s.found.push((k, cost, 0));
            }
            // All that was typed is used up here: the best words that go on.
            if cost <= s.longer && cost < up[n] && node.parent {
                self.best_under(node.child, cost, &mut s.found);
            }
            let least = row[..=n].iter().min().copied().unwrap_or(0);
            // (A turned pair needs the row above too.)
            if node.parent && depth < LONGEST && (least <= s.limit || prev.is_none() && least <= s.limit + FIRST) {
                self.walk(s, node.child, Some(node.letter), &row, up, depth + 1);
            }
        }
    }

    /// The most used words from node `first` down.
    fn best_under(&self, first: u32, cost: i32, out: &mut Vec<(u32, i32, i32)>) {
        // (How often; a whole word before a branch; node; how deep.)
        let mut heap: BinaryHeap<(i32, bool, u32, i32)> = BinaryHeap::new();
        let open = |heap: &mut BinaryHeap<_>, at: u32, deep: i32| {
            for (k, n) in self.siblings(at) {
                if n.usage > 0 && n.flags & NEVER == 0 {
                    heap.push((n.usage, true, k, deep));
                }
                if n.parent {
                    let best = self.siblings(n.child).map(|c| c.1.best).max().unwrap_or(0);
                    heap.push((best, false, n.child, deep + 1));
                }
            }
        };
        open(&mut heap, first, 1);
        let mut got = 0;
        while let Some((_, word, k, deep)) = heap.pop() {
            if word {
                out.push((k, cost, deep));
                got += 1;
                if got == 6 {
                    return;
                }
            } else if (deep as usize) < LONGEST {
                open(&mut heap, k, deep);
            }
        }
    }
}

/// What it costs to have typed `typed` for `word`.
fn distance(typed: &[u8], word: &str) -> i32 {
    let mut up2 = first_row(typed);
    let (mut up, mut prev) = (up2, None);
    for b in word.bytes() {
        let c = number(b);
        let row = next_row(typed, c, prev, &up, &up2);
        (up2, up, prev) = (up, row, Some(c));
    }
    up[typed.len()]
}
