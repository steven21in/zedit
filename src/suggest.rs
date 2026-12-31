//! Word suggestions over the on-screen keyboard, and corrections (apps/words). Only for
//! what is typed on the screen's keys, and only in texts: code is never corrected. (For a
//! real keyboard, and in the text boxes, the desktop shows words: src/wordbar.rs.)

use crate::canvas::{Canvas, Rect, rect};
use crate::keys::Key;
use crate::syntax;
use crate::ui::{Act, App, Focus, Host, PANEL, WHITE};
use crate::view::ACCENT;
use alloc::format;
use alloc::string::String;
use words::learned::Learned;
use words::{Edit, Helper, LOOK, Lesson, OFFERS};

/// What the desktop is told of a word to learn: how, the word before, the word.
fn line(l: &Lesson) -> String {
    format!("{}\t{}\t{}", l.sure as u8, l.before.as_deref().unwrap_or(""), l.word)
}

impl App {
    /// Do the keys help with words here?
    fn helps(&self) -> bool {
        self.keys && self.writes()
    }

    /// Are words written at the caret?
    pub(crate) fn writes(&self) -> bool {
        let t = &self.tabs[self.cur];
        self.focus == Focus::Text && !self.panel.open && self.sheet.is_none() && syntax::is_prose(t.code.lang) && !t.doc.has_selected() && t.doc.block().is_none()
    }

    /// How tall the row of suggestions is.
    pub(crate) fn offers_h(&self) -> i32 {
        let t = &self.tabs[self.cur];
        if self.focus == Focus::Text && !self.panel.open && self.sheet.is_none() && syntax::is_prose(t.code.lang) && self.words.on() { self.s(56) } else { 0 }
    }

    /// The keys came up: what the person wants now, and what they taught other keyboards.
    pub(crate) fn hear(&mut self, host: &mut dyn Host) {
        if self.words.dict.is_none() {
            self.words = Helper::new(host.words());
        }
        let now = host.typing();
        if now != self.told {
            self.told = now;
            self.words.wants = now as u8;
            self.words.learned = Learned::from_text(&host.learned());
            self.dirty = true;
        }
    }

    /// The text before the caret in its line, and the letter after it.
    pub(crate) fn around(&self) -> (String, Option<char>) {
        let d = &self.tabs[self.cur].doc;
        let (at, l) = (d.at(), d.line_of(d.at()));
        let mut from = d.line_start(l).max(at.saturating_sub(LOOK));
        while !d.text().is_char_boundary(from) {
            from += 1;
        }
        (d.part(from..at), d.text().byte_slice(at..d.line_end(l)).chars().next())
    }

    fn put(&mut self, host: &mut dyn Host, e: &Edit) {
        self.bar.within = None;
        let back: usize = self.around().0.chars().rev().take(e.back).map(char::len_utf8).sum();
        let d = &mut self.tabs[self.cur].doc;
        let at = d.at();
        // (Enter indents as it always does.)
        match e.text.strip_suffix('\r') {
            Some(t) => {
                d.replace(at - back..at, t);
                d.enter();
            }
            None => d.replace(at - back..at, &e.text),
        }
        self.changed();
        self.teach(host);
    }

    fn teach(&mut self, host: &mut dyn Host) {
        for l in self.words.lessons() {
            host.learn(&line(&l));
        }
    }

    /// A key of the keyboard on the screen. True: it is done with.
    pub(crate) fn help(&mut self, host: &mut dyn Host, k: Key) -> bool {
        let c = match k {
            Key::Char(c) => Some(c),
            Key::Enter => Some('\r'),
            Key::Back => None,
            Key::Shift | Key::Page | Key::Hide => return false,
            _ => {
                self.words.moved();
                return false;
            }
        };
        if !self.helps() {
            self.words.moved();
            return false;
        }
        let (before, after) = self.around();
        let e = match c {
            Some(c) => self.words.typed(&before, after, c),
            None => self.words.back(&before),
        };
        match e {
            Some(e) => self.put(host, &e),
            None => {
                self.teach(host);
                return false;
            }
        }
        true
    }

    pub(crate) fn pick_offer(&mut self, host: &mut dyn Host, k: usize) {
        let (before, _) = self.around();
        if self.helps() && let Some(e) = self.words.pick(&before, k) {
            self.put(host, &e);
        }
    }

    pub(crate) fn draw_offers(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, PANEL);
        self.hits.push((r, Act::Nothing));
        let (before, after) = self.around();
        let offers = if self.helps() { self.words.look(&before, after).to_vec() } else { return };
        let fixed = offers.iter().any(|o| o.fix);
        let w = r.w / OFFERS as i32;
        for (k, o) in offers.iter().enumerate() {
            let b = rect(r.x + k as i32 * w, r.y, w, r.h);
            let act = Act::Offer(k);
            if k > 0 {
                c.fill(rect(b.x, b.y + self.s(16), self.s(2).max(1), b.h - self.s(24)), 0x3A404F);
            }
            let down = self.pressed(act);
            if down || o.fix {
                c.round(rect(b.x + self.s(8), b.y + self.s(6), b.w - self.s(16), b.h - self.s(8)), self.s(10), if down { ACCENT } else { 0x3A404F });
            }
            let t = if o.keep && fixed { format!("\u{201c}{}\u{201d}", o.text) } else { o.text.clone() };
            c.centred(b.inset(self.s(14)), &t, self.s(23), o.fix, if o.fix || down { WHITE } else { 0xD6DAE3 });
            self.hits.push((b, act));
        }
    }
}
