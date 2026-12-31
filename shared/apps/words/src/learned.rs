//! What this person types that the word list doesn't have: words of their own, and which
//! word follows which. The desktop keeps it on the disk (src/typing.rs) as text, a line for
//! each: "word TIMES" or "before word TIMES".

use crate::Lesson;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The most words, and the most pairs. The least used goes first.
pub const WORDS: usize = 2000;
pub const PAIRS: usize = 3000;
/// Letters in the longest word learned.
pub const LONGEST: usize = 24;
/// A word counts once it was typed this often: once can be a slip.
const TWICE: u32 = 2;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Learned {
    /// By its small letters: as written, how often.
    words: BTreeMap<String, (String, u32)>,
    pairs: BTreeMap<(String, String), u32>,
}

impl Learned {
    pub fn from_text(t: &str) -> Learned {
        let mut l = Learned::default();
        let good = |w: &str| !w.is_empty() && w.len() <= LONGEST && w.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'');
        for line in t.lines() {
            let p: Vec<&str> = line.split(' ').collect();
            let Some(n) = p.last().and_then(|n| n.parse().ok()) else { continue };
            match p[..] {
                [w, _] if good(w) && l.words.len() < WORDS => drop(l.words.insert(w.to_ascii_lowercase(), (w.into(), n))),
                [a, b, _] if good(a) && good(b) && l.pairs.len() < PAIRS => drop(l.pairs.insert((a.into(), b.into()), n)),
                _ => {}
            }
        }
        l
    }

    pub fn text(&self) -> String {
        let mut t: String = self.words.values().map(|(w, n)| format!("{w} {n}\n")).collect();
        t.extend(self.pairs.iter().map(|((a, b), n)| format!("{a} {b} {n}\n")));
        t
    }

    /// Words of their own (that count already).
    pub fn count(&self) -> usize {
        self.words.values().filter(|w| w.1 >= TWICE).count()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.pairs.is_empty()
    }

    pub fn knows(&self, low: &str) -> bool {
        self.words.get(low).is_some_and(|w| w.1 >= TWICE)
    }

    /// The words that count, as written, and how often each was typed.
    pub(crate) fn words(&self) -> impl Iterator<Item = (&str, &str, u32)> {
        self.words.iter().filter(|w| w.1.1 >= TWICE).map(|(low, (w, n))| (low.as_str(), w.as_str(), *n))
    }

    /// How often `word` came after `before`.
    pub(crate) fn pair(&self, before: &str, word: &str) -> u32 {
        // (Most people's is small, and most words follow nothing in it.)
        self.followers(before).find(|(w, _)| *w == word).map_or(0, |p| p.1)
    }

    fn followers(&self, before: &str) -> impl Iterator<Item = (&str, u32)> {
        let from = (before.to_string(), String::new());
        self.pairs.range(from..).take_while(move |p| p.0.0 == before).map(|p| (p.0.1.as_str(), *p.1))
    }

    /// What came after `before` more than once, most often first.
    pub(crate) fn after(&self, before: &str) -> Vec<String> {
        let mut f: Vec<(&str, u32)> = self.followers(before).filter(|p| p.1 >= TWICE).collect();
        f.sort_by_key(|p| core::cmp::Reverse(p.1));
        f.iter().take(crate::OFFERS).map(|(w, _)| self.words.get(*w).map_or_else(|| w.to_string(), |w| w.0.clone())).collect()
    }

    pub fn learn(&mut self, l: &Lesson) {
        let low = l.word.to_ascii_lowercase();
        if let Some(b) = &l.before {
            let n = self.pairs.entry((b.clone(), low)).or_insert(0);
            *n = n.saturating_add(1);
            if self.pairs.len() > PAIRS {
                let least = self.pairs.iter().min_by_key(|p| p.1).map(|p| p.0.clone());
                least.map(|k| self.pairs.remove(&k));
            }
            return;
        }
        let w = self.words.entry(low).or_insert((l.word.clone(), 0));
        w.1 = if l.sure { w.1.max(1) + 1 } else { w.1.saturating_add(1) };
        if self.words.len() > WORDS {
            let least = self.words.iter().min_by_key(|w| w.1.1).map(|w| w.0.clone());
            least.map(|k| self.words.remove(&k));
        }
    }
}
