//! Word suggestions and corrections for the on-screen keyboards of Zarus OS's own
//! programs, without anything that needs Zarus OS: the same code runs in the tests on a PC.
//!
//! - `dict`: the words in WORDS.BIN (tools/mkwords.py), and those close to what was typed
//! - `learned`: the words and pairs this person uses that aren't in there
//! - `Helper` (here): what to offer while a word is being typed, what to put in its place at
//!   its end, and taking that back
//!
//! How it behaves follows Android's keyboard (LatinIME): a correction goes in with the
//! space or sign after the word, Backspace right after it brings back what was typed, and
//! a sign after a suggestion takes the place of its space. The code is our own.
//!
//! Test: cargo test   (in this folder)
#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod dict;
pub mod learned;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use dict::Dict;
use learned::Learned;

/// What the person wants (Settings > Keyboard > On-screen), as bits.
pub const SUGGEST: u8 = 1;
pub const CORRECT: u8 = 2;
pub const LEARN: u8 = 4;

/// Suggestions shown side by side.
pub const OFFERS: usize = 3;
/// Letters before the caret that are looked at.
pub const LOOK: usize = 120;

/// A change to the text: erase `back` letters before the caret, then type `text`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Edit {
    pub back: usize,
    pub text: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Offer {
    pub text: String,
    /// The next space puts this in place of what was typed.
    pub fix: bool,
    /// What was typed, as it is: picking it keeps it, now and later.
    pub keep: bool,
}

/// Something for the desktop to remember (or, with None, a word on its own).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lesson {
    pub before: Option<String>,
    pub word: String,
    /// It counts at once: the person insisted on it.
    pub sure: bool,
}

/// Slips that are words themselves, or as close to another: always these.
#[rustfmt::skip]
const SURE: [(&str, &str); 14] = [
    ("cant", "can't"), ("wont", "won't"), ("wierd", "weird"), ("helo", "hello"), ("tounge", "tongue"), ("english", "English"), ("alot", "a lot"),
    ("arent", "aren't"), ("wasnt", "wasn't"), ("havent", "haven't"), ("youre", "you're"), ("theyre", "they're"), ("thats", "that's"), ("whats", "what's"),
];

/// The word at the caret.
struct Now<'a> {
    word: &'a str,
    /// The word before it in the same sentence.
    before: Option<&'a str>,
    /// Can it be corrected? (Not the second half of one with a hyphen.)
    whole: bool,
}

#[derive(Default)]
pub struct Helper<'a> {
    pub dict: Option<Dict<'a>>,
    pub learned: Learned,
    pub wants: u8,
    /// Only other words than the one typed (nothing here corrects it, so it needs no
    /// keeping).
    pub others: bool,
    offers: Vec<Offer>,
    /// The correction just made: what was typed, and what stands there now.
    fixed: Option<(String, String)>,
    /// A suggestion was picked just now: its space gives way to a sign.
    spaced: bool,
    lessons: Vec<Lesson>,
}

fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '\''
}

/// Ends a word, and corrects it.
fn ends(c: char) -> bool {
    matches!(c, ' ' | '\r' | '\n' | '.' | ',' | '!' | '?' | ';' | ':' | ')' | '"')
}

/// The word that ends where `text` does. None: what is there isn't one (an address, a
/// number, a name with signs in it).
fn word_at_end(text: &str) -> Option<Now<'_>> {
    let start = text.rfind(char::is_whitespace).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
    let token = text[start..].trim_start_matches(['(', '"', '\'', '[', '\u{201c}', '\u{2018}', '*']);
    let (whole, word) = token.rsplit_once('-').map_or((true, token), |(_, w)| (false, w));
    let first = if whole { word } else { token };
    if !first.chars().all(|c| is_letter(c) || c == '-') {
        return None;
    }
    Some(Now { word, before: last_word(&text[..start]).filter(|_| whole), whole })
}

/// The last word of `text`, if the sentence goes on after it.
fn last_word(text: &str) -> Option<&str> {
    let t = text.trim_end_matches([' ', ',', '\u{201d}', '"']);
    let w = &t[t.rfind(|c| !is_letter(c)).map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8))..];
    (!w.is_empty() && !text.ends_with('\n')).then_some(w)
}

/// `w` with the capitals of `like`, what was typed: a first capital, or all of them.
fn cased(w: &str, like: &str) -> String {
    let mut c = like.chars().filter(|c| c.is_ascii_alphabetic());
    match (c.next(), c.next()) {
        (Some(a), Some(_)) if a.is_ascii_uppercase() && like.chars().all(|c| !c.is_ascii_lowercase()) => w.to_ascii_uppercase(),
        (Some(a), _) if a.is_ascii_uppercase() => w[..1].to_ascii_uppercase() + &w[1..],
        _ => w.to_string(),
    }
}

impl<'a> Helper<'a> {
    pub fn new(data: &'a [u8]) -> Helper<'a> {
        Helper { dict: Dict::new(data), wants: SUGGEST | CORRECT | LEARN, ..Helper::default() }
    }

    /// Is there anything to show?
    pub fn on(&self) -> bool {
        self.wants & SUGGEST != 0 && self.dict.is_some()
    }

    /// What `look` found last.
    pub fn offers(&self) -> &[Offer] {
        &self.offers
    }

    fn known(&self, low: &str) -> bool {
        self.learned.knows(low) || self.dict.as_ref().is_some_and(|d| d.right(low))
    }

    /// What to offer now: `before` is the text before the caret (its last `LOOK` letters
    /// do), `after` the letter behind it.
    pub fn look(&mut self, before: &str, after: Option<char>) -> &[Offer] {
        self.offers.clear();
        let Some(d) = self.dict.as_ref().filter(|_| self.wants & (SUGGEST | CORRECT) != 0 && !after.is_some_and(is_letter)) else { return &self.offers };
        let Some(now) = word_at_end(before) else { return &self.offers };
        let prev = now.before.map(str::to_ascii_lowercase);
        if now.word.is_empty() {
            if let Some(p) = &prev {
                let mut next = self.learned.after(p);
                next.extend(d.after(p));
                for w in next {
                    if self.offers.len() < OFFERS && self.offers.iter().all(|o| o.text != w) {
                        self.offers.push(Offer { text: w, fix: false, keep: false });
                    }
                }
            }
            return &self.offers;
        }
        let low = now.word.to_ascii_lowercase();
        let found = d.close(&low, prev.as_deref(), &self.learned);
        let fix = if self.wants & CORRECT != 0 && now.whole { self.fix(&now, &low, &found) } else { None };
        let mut push = |text: String, fix: bool, keep: bool| {
            if self.offers.len() < OFFERS && self.offers.iter().all(|o| o.text != text) {
                self.offers.push(Offer { text, fix, keep });
            }
        };
        if !self.others {
            push(now.word.to_string(), false, true);
        }
        if let Some(f) = fix {
            push(f, true, false);
        }
        for t in found.iter().map(|w| cased(&w.text, now.word)).filter(|t| !self.others || t != now.word) {
            push(t, false, false);
        }
        &self.offers
    }

    /// What the next space puts in place of the word being typed.
    fn fix(&self, now: &Now, low: &str, found: &[dict::Found]) -> Option<String> {
        let inner = now.word.chars().skip(1).any(|c| c.is_ascii_uppercase());
        if inner || self.learned.knows(low) {
            return None;
        }
        if let Some(s) = SURE.iter().find(|s| s.0 == low) {
            return Some(cased(s.1, now.word));
        }
        if self.dict.as_ref().is_some_and(|d| d.plain(low)) {
            return None;
        }
        let best = found.iter().find(|f| !f.longer)?;
        let second = found.iter().filter(|f| !f.longer && f.text != best.text).map(|f| f.score).max();
        let limit = match low.len() {
            0 | 1 => 0,
            2 => 42,
            3 => 55,
            4 | 5 => 75,
            6..=8 => 105,
            _ => 125,
        };
        // Far more likely a word that isn't finished: the person decides.
        if found.iter().any(|f| f.longer && f.cost == 0 && f.score > best.score + 40) && best.cost > 6 {
            return None;
        }
        // A capital inside a sentence: a name we don't know, not a slip.
        let name = now.before.is_some() && now.word.starts_with(|c: char| c.is_ascii_uppercase());
        if best.cost > if name { 10 } else { limit } || best.cost > 0 && (best.usage < 105 || second.is_some_and(|s| best.score - s < 6)) {
            return None;
        }
        Some(cased(&best.text, now.word)).filter(|t| t != now.word)
    }

    /// `c` is being typed after `before`. Some: do this instead (it holds `c` too).
    pub fn typed(&mut self, before: &str, after: Option<char>, c: char) -> Option<Edit> {
        let spaced = core::mem::take(&mut self.spaced);
        self.fixed = None;
        if spaced && matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | ')') && before.ends_with(' ') {
            return Some(Edit { back: 1, text: c.to_string() });
        }
        if !ends(c) || self.wants & (CORRECT | LEARN) == 0 {
            return None;
        }
        self.look(before, after);
        let fix = self.offers.iter().find(|o| o.fix).map(|o| o.text.clone());
        let now = word_at_end(before)?;
        let edit = fix.map(|f| Edit { back: now.word.chars().count(), text: f + c.encode_utf8(&mut [0; 4]) });
        if let Some(e) = &edit {
            let mut was = String::from(now.word);
            was.push(c);
            self.fixed = Some((was, e.text.clone()));
        } else if now.whole && !after.is_some_and(is_letter) {
            self.learn(now.before, now.word, false);
        }
        edit
    }

    /// Backspace after `before`: Some brings back what was typed before the correction.
    pub fn back(&mut self, before: &str) -> Option<Edit> {
        self.spaced = false;
        let (was, is) = self.fixed.take()?;
        if !before.ends_with(is.as_str()) {
            return None;
        }
        self.learn(None, was.trim_end_matches(|c| !is_letter(c)), true);
        Some(Edit { back: is.chars().count(), text: was })
    }

    /// Suggestion `k` was tapped.
    pub fn pick(&mut self, before: &str, k: usize) -> Option<Edit> {
        let o = self.offers.get(k)?.clone();
        let now = word_at_end(before)?;
        self.learn(now.before, &o.text, o.keep);
        (self.fixed, self.spaced) = (None, true);
        Some(Edit { back: now.word.chars().count(), text: o.text + " " })
    }

    /// The caret went elsewhere, or a key with no letter was pressed.
    pub fn moved(&mut self) {
        (self.fixed, self.spaced) = (None, false);
    }

    fn learn(&mut self, before: Option<&str>, word: &str, sure: bool) {
        let low = word.to_ascii_lowercase();
        if self.wants & LEARN == 0 || low.len() < 2 || low.len() > learned::LONGEST || self.dict.as_ref().is_some_and(|d| d.never(&low)) {
            return;
        }
        // Words in the list need no learning, only what they follow.
        let before = before.map(str::to_ascii_lowercase).filter(|b| self.known(&low) && self.known(b));
        if before.is_none() && self.dict.as_ref().is_some_and(|d| d.right(&low)) {
            return;
        }
        // (At a sentence's start the capital says nothing.)
        let word = if before.is_none() && !sure && self.learned.knows(&low) { return } else if word.chars().skip(1).any(|c| c.is_ascii_uppercase()) { word.into() } else { low };
        let l = Lesson { before, word, sure };
        self.learned.learn(&l);
        self.lessons.push(l);
    }

    /// What was learned since the last call, for the desktop to keep.
    pub fn lessons(&mut self) -> Vec<Lesson> {
        core::mem::take(&mut self.lessons)
    }
}

#[cfg(test)]
mod tests;
