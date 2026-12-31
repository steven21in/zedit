//! The Find in Files part of the window: what to look for and where, the lines found, and
//! replacing in those with a tick, which one Undo takes back in every file.

use crate::canvas::{Canvas, Icon, Rect, rect};
use crate::doc::{self, Doc, TAB};
use crate::field::Field;
use crate::find::Template;
use crate::infiles::{Found, Job, Line, State, Which, mark, same};
use crate::sheets::Then;
use crate::ui::{Act, App, BAR, BUTTON, CARD, EDGE, FIELD, Focus, Host, PANEL, RED, WHITE, count};
use crate::view::{ACCENT, BG, DIM, HIT, NEW, NEW_INK, OLD, OLD_INK, TEXT};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// Old versions kept for Undo, all together.
const KEPT_MAX: usize = 256 << 20;

/// A file on the drive that was changed.
struct Change {
    place: String,
    name: String,
    /// The other version of it: the old one, or after Undo the new one.
    kept: Vec<u8>,
    /// `mark` of what is on the drive.
    now: u64,
}

/// One replace in many files.
struct Batch {
    /// Its number in the texts that were open (`Doc::undo`).
    group: u32,
    files: Vec<Change>,
}

/// What goes on, a file at a time.
enum Work {
    Replace { with: Template, next: usize, batch: Batch, tally: Tally },
    /// Undo, or do again (true).
    Undo { again: bool, next: usize, batch: Batch, tally: Tally },
}

#[derive(Default)]
struct Tally {
    hits: usize,
    files: usize,
    /// Files that were changed since, and those that couldn't be written, with why.
    changed: usize,
    failed: usize,
    why: String,
}

pub struct Panel {
    pub open: bool,
    /// The folder searched, by its lasting address.
    pub to: String,
    pub types: Field,
    pub inside: bool,
    pub skip: bool,
    /// Search what is in open files, not what was saved of them.
    pub unsaved: bool,
    pub job: Option<Job>,
    work: Option<Work>,
    past: Vec<Batch>,
    next: Vec<Batch>,
    /// The line the keys are on: file and line.
    pub(crate) row: (usize, usize),
    pub scroll: i32,
    pub max: i32,
    /// When it was drawn last while something goes on.
    drawn: u64,
}

impl Panel {
    pub fn new() -> Panel {
        Panel { open: false, to: String::new(), types: Field::new(300), inside: true, skip: true, unsaved: true, job: None, work: None, past: vec![], next: vec![], row: (0, 0), scroll: 0, max: 0, drawn: 0 }
    }

    pub fn busy(&self) -> bool {
        self.work.is_some() || self.job.as_ref().is_some_and(|j| j.state == State::Looking)
    }

    pub fn can_undo(&self, again: bool) -> bool {
        self.work.is_none() && !if again { &self.next } else { &self.past }.is_empty()
    }
}

/// "Stick|USB|Documents/old" as "Stick > Documents > old".
fn path(to: &str) -> String {
    let mut p = to.splitn(3, '|');
    let (drive, folder) = (p.next().unwrap_or(""), p.nth(1).unwrap_or(""));
    if folder.is_empty() { drive.into() } else { format!("{drive} > {}", folder.replace('/', " > ")) }
}

fn many(n: usize, one: &str) -> String {
    let end = match (n, one) {
        (1, _) => "",
        (_, "match") => "es",
        _ => "s",
    };
    format!("{} {one}{end}", count(n))
}

impl App {
    pub(crate) fn open_panel(&mut self, host: &mut dyn Host) {
        self.take_selected();
        self.panel.open = true;
        if self.panel.to.is_empty() {
            self.panel.to = self.tab().place.clone();
        }
        if self.panel.to.is_empty() {
            let places = host.list("places").unwrap_or_default();
            self.panel.to = places.first().map_or(String::new(), |p| lasting(&p.to, &places));
        }
        self.focus = Focus::Find;
        self.bar.find.select_all();
        self.new_pattern();
        (self.handles, self.pill, self.fling) = (false, false, None);
    }

    pub(crate) fn close_panel(&mut self) {
        self.go_tab(self.cur);
    }

    /// Escape, or Stop.
    pub(crate) fn stop_panel(&mut self, host: &mut dyn Host) {
        if let Some(j) = &mut self.panel.job {
            j.stop();
        }
        if let Some(w) = self.panel.work.take() {
            self.end_work(host, w, true);
        }
        self.dirty = true;
    }

    /// Start the search.
    pub(crate) fn look(&mut self, host: &mut dyn Host) {
        if self.bar.query.text.is_empty() || self.panel.work.is_some() {
            return;
        }
        let p = &mut self.panel;
        let which = Which { types: p.types.to_string(), inside: p.inside, skip: p.skip };
        (p.scroll, p.row) = (0, (0, 0));
        // (What is wrong with a pattern is shown already.)
        p.job = Job::new(&self.bar.query, &p.to, which).ok();
        self.keys = false;
        self.dirty = true;
        self.keep(host);
    }

    /// The matches found are of another pattern than the one typed now.
    fn stale(&self) -> bool {
        self.panel.job.as_ref().is_some_and(|j| j.query != self.bar.query)
    }

    /// Go on for a few ms with whatever goes on.
    pub(crate) fn panel_on(&mut self, host: &mut dyn Host, now: u64) {
        if !self.panel.busy() {
            return;
        }
        if let Some(mut j) = self.panel.job.take_if(|j| j.state == State::Looking) {
            let tabs = if self.panel.unsaved { self.tabs.as_slice() } else { &[] };
            let unsaved = |place: &str, name: &str| tabs.iter().find(|t| t.doc.dirty() && same(&t.place, &t.name, place, name)).map(|t| t.doc.text().to_string());
            while j.state == State::Looking && host.now() < now + 12 {
                j.step(host, &unsaved);
            }
            self.panel.job = Some(j);
        }
        while self.panel.work.is_some() && host.now() < now + 12 {
            self.work_on(host);
        }
        // Drawn a few times a second: the search is what matters.
        if self.panel.open && (!self.panel.busy() || now >= self.panel.drawn + 120) {
            self.panel.drawn = now;
            self.dirty = true;
        }
    }

    // ---- replacing, and undoing it ----

    pub(crate) fn replace_ticked(&mut self, host: &mut dyn Host) {
        if self.panel.busy() || !self.bar.error.is_empty() {
            return;
        }
        if self.stale() {
            return self.say(host, "The pattern has changed. Search again first.");
        }
        if self.panel.job.as_ref().is_none_or(|j| j.ticked().0 == 0) {
            return self.say(host, "Nothing is ticked");
        }
        self.groups += 1;
        let with = Template::new(&self.bar.with, self.bar.query.regex);
        self.panel.next.clear();
        self.panel.work = Some(Work::Replace { with, next: 0, batch: Batch { group: self.groups, files: vec![] }, tally: Tally::default() });
        (self.focus, self.keys, self.dirty) = (Focus::Results, false, true);
    }

    pub(crate) fn undo_panel(&mut self, again: bool) {
        if self.panel.can_undo(again) {
            let from = if again { &mut self.panel.next } else { &mut self.panel.past };
            if let Some(batch) = from.pop() {
                self.start_undo(again, batch);
            }
        }
    }

    /// The replace whose number is `group` is undone (or done again) as a whole. False: there is none.
    pub(crate) fn undo_group(&mut self, again: bool, group: u32) -> bool {
        let from = if again { &mut self.panel.next } else { &mut self.panel.past };
        let Some(i) = from.iter().position(|b| b.group == group && group != 0) else { return false };
        if self.panel.work.is_none() {
            let batch = from.remove(i);
            self.start_undo(again, batch);
        }
        true
    }

    fn start_undo(&mut self, again: bool, batch: Batch) {
        if let Some(j) = &mut self.panel.job {
            j.stop();
        }
        self.panel.work = Some(Work::Undo { again, next: 0, batch, tally: Tally::default() });
        self.dirty = true;
    }

    fn work_on(&mut self, host: &mut dyn Host) {
        let Some(mut w) = self.panel.work.take() else { return };
        let more = match &mut w {
            Work::Replace { with, next, batch, tally } => {
                let files = self.panel.job.as_ref().map_or(0, |j| j.files.len());
                if *next < files {
                    self.replace_file(host, *next, with, batch, tally);
                }
                *next += 1;
                *next < files && !self.make_room(batch, tally)
            }
            Work::Undo { again, next, batch, tally } => {
                if let Some(c) = batch.files.get_mut(*next) {
                    self.undo_file(host, c, batch.group, *again, tally);
                }
                *next += 1;
                *next < batch.files.len()
            }
        };
        if more {
            self.panel.work = Some(w);
        } else {
            self.end_work(host, w, false);
        }
    }

    /// Forget the oldest replaces when too much is kept for Undo. True: this one alone is too much.
    fn make_room(&mut self, batch: &Batch, tally: &mut Tally) -> bool {
        let size = |b: &Batch| b.files.iter().map(|c| c.kept.len()).sum::<usize>();
        let now = size(batch);
        while !self.panel.past.is_empty() && now + self.panel.past.iter().map(size).sum::<usize>() > KEPT_MAX {
            self.panel.past.remove(0);
        }
        if now > KEPT_MAX {
            tally.why = "It stopped there, because no more old versions can be kept for Undo".into();
        }
        now > KEPT_MAX
    }

    fn tab_of(&self, place: &str, name: &str) -> Option<usize> {
        self.tabs.iter().position(|t| same(&t.place, &t.name, place, name))
    }

    /// Look at the file again in the results: its text is `text` now.
    fn found_again(&mut self, place: &str, name: &str, text: String, done: usize) {
        if let Some(j) = &mut self.panel.job
            && let Some(i) = j.files.iter().position(|f| f.is(place, name))
        {
            j.again(i, text, done);
        }
    }

    fn replace_file(&mut self, host: &mut dyn Host, i: usize, with: &Template, batch: &mut Batch, tally: &mut Tally) {
        let Some(j) = &self.panel.job else { return };
        let f = &j.files[i];
        let hits = f.ticked();
        if hits.is_empty() || f.fixed {
            return;
        }
        let (place, name, was) = (f.place.clone(), f.name.clone(), f.mark);
        let new_text = |t: &str| (mark(t.as_bytes()) == was).then(|| j.finder.replace(t, 0..t.len(), &hits, with));
        let tab = self.tab_of(&place, &name);
        let done = if let Some(k) = tab.filter(|&k| self.tabs[k].doc.dirty()) {
            // Open, with changes that aren't saved: they stay so, with these.
            let Some(new) = new_text(&self.tabs[k].doc.text().to_string()) else {
                tally.changed += 1;
                return;
            };
            self.tabs[k].doc.replace_all(&new, batch.group);
            Ok(new)
        } else {
            host.read(&place, &name, true).and_then(|(_, old)| {
                let Some((text, coding, ends)) = doc::read(old.clone()) else { return Err(String::new()) };
                let new = new_text(&text).ok_or(String::new())?;
                let mut d = Doc::new(&new, coding, ends);
                let bytes = d.bytes();
                host.save(&place, &name, true, &bytes, true)?;
                if let Some(k) = tab {
                    let t = &mut self.tabs[k].doc;
                    t.replace_all(&new, batch.group);
                    t.coding = d.coding;
                    t.saved();
                }
                batch.files.push(Change { place: place.clone(), name: name.clone(), kept: old, now: mark(&bytes) });
                Ok(new)
            })
        };
        match done {
            Ok(new) => {
                tally.hits += hits.len();
                tally.files += 1;
                self.found_again(&place, &name, new, hits.len());
            }
            Err(e) if e.is_empty() => tally.changed += 1,
            Err(e) => {
                tally.failed += 1;
                tally.why = e;
            }
        }
    }

    fn undo_file(&mut self, host: &mut dyn Host, c: &mut Change, group: u32, again: bool, tally: &mut Tally) {
        let tab = self.tab_of(&c.place, &c.name);
        let same_step = tab.is_some_and(|k| self.tabs[k].doc.next_group(again) == group);
        if tab.is_some_and(|k| self.tabs[k].doc.dirty()) && !same_step {
            tally.changed += 1;
            return;
        }
        let on_drive = match host.read(&c.place, &c.name, true) {
            Ok((_, b)) => b,
            Err(e) => {
                tally.failed += 1;
                tally.why = e;
                return;
            }
        };
        if mark(&on_drive) != c.now {
            tally.changed += 1;
            return;
        }
        if let Err(e) = host.save(&c.place, &c.name, true, &c.kept, true) {
            tally.failed += 1;
            tally.why = e;
            return;
        }
        tally.files += 1;
        c.now = mark(&c.kept);
        let Some((text, coding, ends)) = doc::read(core::mem::replace(&mut c.kept, on_drive)) else { return };
        if let Some(k) = tab {
            let d = &mut self.tabs[k].doc;
            if same_step {
                d.undo(again);
            } else {
                d.replace_all(&text, 0);
            }
            (d.coding, d.ends) = (coding, ends);
            d.saved();
        }
        self.found_again(&c.place, &c.name, text, again as usize);
    }

    fn end_work(&mut self, host: &mut dyn Host, w: Work, stopped: bool) {
        self.search_again();
        let (mut t, tally) = match w {
            Work::Replace { batch, tally, .. } => {
                let t = if tally.files == 0 { "Nothing was replaced".to_string() } else { format!("Replaced {} in {}", many(tally.hits, "match"), many(tally.files, "file")) };
                if tally.files > 0 {
                    self.panel.past.push(batch);
                }
                (t, tally)
            }
            Work::Undo { again, next, mut batch, mut tally } => {
                // Texts that were changed without being saved.
                for k in 0..self.tabs.len() {
                    if self.tabs[k].doc.next_group(again) == batch.group {
                        self.tabs[k].doc.undo(again);
                        tally.files += 1;
                        let (place, name, text) = (self.tabs[k].place.clone(), self.tabs[k].name.clone(), self.tabs[k].doc.text().to_string());
                        self.found_again(&place, &name, text, again as usize);
                    }
                }
                // Stopped half way: the rest can still be undone.
                if stopped && next < batch.files.len() {
                    let rest = batch.files.split_off(next);
                    let left = Batch { group: batch.group, files: rest };
                    if again { &mut self.panel.next } else { &mut self.panel.past }.push(left);
                }
                if again { &mut self.panel.past } else { &mut self.panel.next }.push(batch);
                let t = format!("{} in {}", if again { "Replaced again" } else { "Undone" }, many(tally.files, "file"));
                (t, tally)
            }
        };
        if stopped {
            t.push_str(", then stopped");
        }
        if tally.changed > 0 {
            t.push_str(&format!(". {} changed since and stayed as {}", many(tally.changed, "file"), if tally.changed == 1 { "it is" } else { "they are" }));
        }
        if tally.failed > 0 {
            t.push_str(&format!(". {} couldn't be written", many(tally.failed, "file")));
        }
        if !tally.why.is_empty() {
            t.push_str(&format!(": {}", tally.why.trim_end_matches('.')));
        }
        // Files in the side panel may be new ones now.
        self.changed();
        self.say(host, t);
    }

    // ---- the lines found ----

    /// What was tapped in it. False: it isn't one of its own.
    pub(crate) fn panel_act(&mut self, host: &mut dyn Host, a: Act) -> bool {
        match a {
            Act::ClosePanel => self.close_panel(),
            Act::Look if self.panel.busy() => self.stop_panel(host),
            Act::Look => self.look(host),
            Act::ReplaceTicked => self.replace_ticked(host),
            Act::Browse => self.browse(host),
            Act::Inside | Act::Skip | Act::Unsaved => {
                let p = &mut self.panel;
                let v = match a {
                    Act::Inside => &mut p.inside,
                    Act::Skip => &mut p.skip,
                    _ => &mut p.unsaved,
                };
                *v = !*v;
                self.keep(host);
            }
            Act::Hit(i, k) => {
                self.panel.row = (i, k);
                self.open_hit(host);
            }
            // (While files are being changed the ticks stay as they are.)
            Act::TickAll | Act::TickFile(_) | Act::TickLine(..) if self.panel.work.is_none() => {
                self.focus = Focus::Results;
                let Some(j) = &mut self.panel.job else { return true };
                let which = match a {
                    Act::TickFile(i) => i..(i + 1).min(j.files.len()),
                    Act::TickLine(i, k) => {
                        self.panel.row = (i, k);
                        if let Some(f) = j.files.get_mut(i).filter(|f| !f.fixed)
                            && let Some(l) = f.lines.get_mut(k)
                        {
                            l.ticked = !l.ticked;
                        }
                        return true;
                    }
                    _ => 0..j.files.len(),
                };
                let lines = |f: &mut [Found], to: bool| f.iter_mut().filter(|f| !f.fixed).flat_map(|f| &mut f.lines).for_each(|l| l.ticked = to);
                let on = j.files[which.clone()].iter().filter(|f| !f.fixed).flat_map(|f| &f.lines).all(|l| l.ticked);
                lines(&mut j.files[which], !on);
            }
            Act::TickAll | Act::TickFile(_) | Act::TickLine(..) => {}
            _ => return false,
        }
        true
    }

    /// Go to the match the keys are on, in its file.
    pub(crate) fn open_hit(&mut self, host: &mut dyn Host) {
        let (i, k) = self.panel.row;
        let Some(f) = self.panel.job.as_ref().and_then(|j| j.files.get(i)) else { return };
        let Some(l) = f.lines.get(k) else { return };
        let (place, name, was, no, hit) = (f.place.clone(), f.name.clone(), f.mark, l.no, l.hits[0]);
        if !self.open(host, &place, &name) {
            return;
        }
        let d = &mut self.tab().doc;
        if mark(d.text().to_string().as_bytes()) == was {
            d.put(hit.1 as usize, hit.0 as usize);
        } else {
            let at = d.line_start(no);
            d.put(at, at);
        }
        self.show = true;
    }

    /// Up and down in the lines found.
    pub(crate) fn panel_rows(&mut self, n: isize) {
        let Some(j) = &self.panel.job else { return };
        let all = j.files.last().map_or(0, |f| f.before + f.lines.len());
        if all == 0 {
            return;
        }
        let (i, k) = self.panel.row;
        let now = j.files.get(i).map_or(0, |f| f.before + k.min(f.lines.len()));
        let to = now.saturating_add_signed(n).min(all - 1);
        let i = j.files.partition_point(|f| f.before + f.lines.len() <= to);
        let k = to - j.files[i].before;
        self.panel.row = (i, k);
        let (head, row) = (self.s(HEAD), self.s(ROW));
        let y = (i as i32 + 1) * head + to as i32 * row;
        let tall = self.layout().text.h;
        self.panel.scroll = self.panel.scroll.clamp((y + row - tall).max(0), (y - head).max(0));
        self.dirty = true;
    }

    pub(crate) fn tick_row(&mut self, host: &mut dyn Host) {
        let (i, k) = self.panel.row;
        self.panel_act(host, Act::TickLine(i, k));
    }

    /// Pick the folder to look in.
    fn browse(&mut self, host: &mut dyn Host) {
        let to = self.panel.to.clone();
        self.open_files(host, false, Then::Nothing);
        self.pick_folder(host, to);
    }

    // ---- drawing ----

    pub(crate) fn draw_panel(&mut self, c: &mut Canvas, head: Rect, list: Rect, status: Rect) {
        self.draw_found(c, list);
        self.draw_ask(c, head);
        c.fill(status, BAR);
        self.hits.push((status, Act::Nothing));
        let mut parts = vec![];
        if let Some(j) = &self.panel.job {
            let (n, files) = j.ticked();
            if j.hits > 0 {
                parts.push(format!("{} of {} ticked", count(n), count(j.hits)));
                parts.push(format!("{} will change", many(files, "file")));
            }
        }
        if self.panel.can_undo(false) {
            parts.push("Undo takes the last replace back in every file".into());
        } else if !parts.is_empty() {
            parts.push("One Undo takes all of it back".into());
        }
        let mut x = status.x + self.s(22);
        for p in parts {
            x = c.text(x, status.y + (status.h - self.s(19) * 6 / 5) / 2, &p, self.s(19), false, 0xA9AFBD) + self.s(30);
        }
    }

    /// The boxes at the top.
    fn draw_ask(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, CARD);
        self.hits.push((r, Act::Nothing));
        let (pad, h, g, size) = (self.s(16), self.s(50), self.s(12), self.s(20));
        let left = r.x + self.s(120);
        let bw = self.s(190);
        let button = r.right() - pad - bw;
        let label = |a: &App, c: &mut Canvas, y: i32, t: &str| c.line(rect(r.x + a.s(20), y, left - r.x - a.s(20), h), t, size, false, 0xB9BECA);
        let mut y = r.y + pad;
        label(self, c, y, "Find");
        self.draw_find_field(c, rect(left, y, button - g - left, h));
        let busy = self.panel.busy();
        let can = !self.bar.query.text.is_empty() && self.bar.error.is_empty();
        let (t, paper) = if busy { ("Stop", RED) } else { ("Search", if can { ACCENT } else { BUTTON }) };
        self.button(c, rect(button, y, bw, h), t, Act::Look, paper, WHITE);
        y += h + g;
        label(self, c, y, "Replace");
        self.draw_with_field(c, rect(left, y, button - g - left, h));
        let n = self.panel.job.as_ref().map_or(0, |j| j.ticked().0);
        let ok = n > 0 && !busy && self.bar.error.is_empty() && !self.stale();
        let word = if self.bar.with.is_empty() { "Remove" } else { "Replace" };
        let t = if n > 0 { format!("{word} {}", count(n)) } else { "Replace".into() };
        self.button(c, rect(button, y, bw, h), &t, Act::ReplaceTicked, BUTTON, if ok { WHITE } else { DIM });
        y += h + g;
        label(self, c, y, "Look in");
        let types = rect(r.right() - pad - (r.w * 3 / 10).min(self.s(560)), y, (r.w * 3 / 10).min(self.s(560)), h);
        let look = rect(left, y, types.x - self.s(84) - left, h);
        c.ring(look, self.s(10), self.s(2).max(1), EDGE, FIELD);
        c.icon(rect(look.x + self.s(10), y, self.s(34), h), Icon::Folder, self.s(24), 0x8AB4F0);
        let place = path(&self.panel.to);
        c.line(rect(look.x + self.s(52), y, look.w - self.s(160), h), &place, size, false, TEXT);
        c.right_text(rect(look.right() - self.s(110), y, self.s(94), h), "Browse", self.s(19), true, 0xB9BECA);
        self.hits.push((look, Act::Browse));
        c.line(rect(types.x - self.s(66), y, self.s(66), h), "Files", size, false, 0xB9BECA);
        self.draw_field(c, types, Act::TypesField, None, self.focus == Focus::Types);
        if self.panel.types.is_empty() {
            c.line(types.inset(self.s(18)), "All, or *.txt; *.py", self.s(19), false, 0x565C6B);
        }
        y += h + g;
        let mut x = left;
        for (t, a, on) in [
            ("Folders inside it", Act::Inside, self.panel.inside),
            ("Skip programs and pictures", Act::Skip, self.panel.skip),
            ("Unsaved changes in open files too", Act::Unsaved, self.panel.unsaved),
        ] {
            x = self.check(c, x, y, t, a, on);
        }
        if !self.bar.error.is_empty() {
            let e = self.bar.error.clone();
            c.line(rect(x, y, r.right() - pad - x, self.s(26)), &e, self.s(19), false, 0xFF9A9E);
        }
    }

    /// "8 matches in 4 files", and what else there is to say about the search.
    pub(crate) fn told(&self) -> (String, String) {
        let Some(j) = &self.panel.job else { return ("Find in Files".into(), "Searches a folder and shows every line that matches".into()) };
        let files = j.files.iter().filter(|f| !f.lines.is_empty()).count();
        let main = if j.hits == 0 && j.files.iter().any(|f| f.done > 0) { "All replaced".into() } else if j.hits == 0 && j.state != State::Looking { "No matches".into() } else { format!("{} in {}", many(j.hits, "match"), many(files, "file")) };
        let mut more = match &self.panel.work {
            Some(Work::Replace { next, .. }) => format!("Replacing, file {} of {}", count(next + 1), count(j.files.len())),
            Some(Work::Undo { next, batch, .. }) => format!("Going back, file {} of {}", count(next + 1), count(batch.files.len())),
            None if !j.why.is_empty() => return (main, j.why.clone()),
            None if j.state == State::Looking => format!("Searching {}", path(&j.folder)),
            None => format!("{} searched", many(j.looked, "file")),
        };
        match j.state {
            State::Stopped => more.push_str(", then stopped"),
            State::Full => more.push_str(", then too many matches to show. The files after them weren't searched"),
            _ => {}
        }
        if j.failed > 0 {
            more.push_str(&format!(", {} couldn't be read", count(j.failed)));
        }
        if j.slow > 0 {
            more.push_str(&format!(", the pattern took too long on {}", many(j.slow, "line")));
        }
        if self.stale() && !self.panel.busy() {
            more.push_str(". Search again: the pattern has changed");
        }
        (main, more)
    }

    fn draw_found(&mut self, c: &mut Canvas, l: Rect) {
        c.fill(l, BG);
        self.hits.push((l, Act::Nothing));
        let top = rect(l.x, l.y, l.w, self.s(TOP));
        let body = rect(l.x, top.bottom(), l.w, l.h - top.h);
        let was = c.clip;
        if let Some(j) = self.panel.job.take() {
            c.clip = was.and(body);
            self.draw_lines(c, body, &j);
            c.clip = was;
            self.panel.job = Some(j);
        }
        c.fill(top, BG);
        let (size, y) = (self.s(20), top.y + (top.h - self.s(20) * 6 / 5) / 2);
        let (main, more) = self.told();
        let x = c.text(top.x + self.s(20), y, &main, size, true, WHITE) + self.s(16);
        let all = self.panel.job.as_ref().is_some_and(|j| j.files.iter().any(|f| !f.fixed && !f.lines.is_empty()));
        let right = if all {
            let w = c.fonts.width("Tick all", self.s(19), false) + self.s(56);
            let on = self.panel.job.as_ref().is_some_and(|j| j.files.iter().filter(|f| !f.fixed).flat_map(|f| &f.lines).all(|l| l.ticked));
            self.check(c, top.right() - w - self.s(20), top.y + (top.h - self.s(26)) / 2, "Tick all", Act::TickAll, on);
            top.right() - w - self.s(40)
        } else {
            top.right() - self.s(20)
        };
        c.line(rect(x, top.y, right - x, top.h), &more, size, false, DIM);
    }

    fn draw_lines(&mut self, c: &mut Canvas, r: Rect, j: &Job) {
        let (head, row) = (self.s(HEAD), self.s(ROW));
        let rows = j.files.last().map_or(0, |f| f.before + f.lines.len());
        self.panel.max = (j.files.len() as i32 * head + rows as i32 * row + self.s(8) - r.h).max(0);
        self.panel.scroll = self.panel.scroll.clamp(0, self.panel.max);
        let top_of = |i: usize| r.y + i as i32 * head + j.files[i].before as i32 * row - self.panel.scroll;
        let first = {
            let (mut a, mut b) = (0, j.files.len());
            while a < b {
                let m = (a + b) / 2;
                if top_of(m) + head + j.files[m].lines.len() as i32 * row <= r.y { a = m + 1 } else { b = m }
            }
            a
        };
        let right = r.right() - self.s(26);
        let regex_ok = self.bar.error.is_empty() && !self.stale();
        let with = (regex_ok && !self.bar.with.is_empty()).then(|| Template::new(&self.bar.with, self.bar.query.regex));
        let tops: Vec<(usize, i32)> = (first..j.files.len()).map(|i| (i, top_of(i))).take_while(|t| t.1 < r.bottom()).collect();
        for (i, y) in tops {
            let f = &j.files[i];
            let b = rect(r.x, y, r.w, head);
            c.fill(b, PANEL);
            if !f.fixed && !f.lines.is_empty() {
                let on = f.lines.iter().all(|l| l.ticked);
                self.tick_box(c, rect(b.x, y, self.s(60), head).and(r), b.x + self.s(20), y, head, on, f.lines.iter().any(|l| l.ticked), Act::TickFile(i));
            }
            let size = self.s(20);
            let ty = y + (head - size * 6 / 5) / 2;
            let x = c.text(b.x + self.s(60), ty, &f.name, size, true, TEXT) + self.s(14);
            let folder = path(&f.place);
            c.line(rect(x, y, right - self.s(330) - x, head), &folder, size, false, DIM);
            let (t, ink) = match (f.done, f.fixed) {
                (0, true) => (format!("Not a text file, {}", many(f.hits(), "match")), DIM),
                (0, _) => (count(f.hits()), DIM),
                _ if f.lines.is_empty() => ("Replaced".into(), NEW_INK),
                _ => (format!("Replaced, {} left", count(f.hits())), NEW_INK),
            };
            c.right_text(rect(right - self.s(320), y, self.s(316), head), &t, size, false, ink);
            let skip = ((r.y - y - head) / row).max(0) as usize;
            for (k, l) in f.lines.iter().enumerate().skip(skip) {
                let ly = y + head + k as i32 * row;
                if ly >= r.bottom() {
                    break;
                }
                let b = rect(r.x, ly, r.w, row);
                if self.focus == Focus::Results && self.panel.row == (i, k) {
                    c.fill(b, 0x0B2A4A);
                }
                self.hits.push((b.and(r), Act::Hit(i, k)));
                if !f.fixed {
                    self.tick_box(c, rect(b.x, ly, self.s(66), row).and(r), b.x + self.s(28), ly, row, l.ticked, false, Act::TickLine(i, k));
                }
                self.draw_line(c, rect(b.x, ly, right - b.x, row), j, l, with.as_ref());
            }
        }
        self.draw_thumb(c, rect(right, r.y, r.right() - right, r.h));
    }

    fn draw_thumb(&mut self, c: &mut Canvas, r: Rect) {
        if self.panel.max <= 0 {
            return;
        }
        let all = (self.panel.max + r.h) as i64;
        let th = (r.h as i64 * r.h as i64 / all).max(self.s(48) as i64);
        let y = (r.h as i64 - th) * self.panel.scroll as i64 / self.panel.max as i64;
        let tw = self.s(8);
        c.round(rect(r.right() - tw - self.s(5), r.y + y as i32, tw, th as i32), tw / 2, 0x434A58);
        self.hits.push((r, Act::Thumb));
    }

    /// The scroll bar was taken at y.
    pub(crate) fn panel_thumb(&mut self, y: i32) {
        let l = self.layout().text;
        let top = l.y + self.s(TOP);
        let h = (l.bottom() - top).max(1);
        self.panel.scroll = ((y - top).clamp(0, h) as i64 * self.panel.max as i64 / h as i64) as i32;
        self.dirty = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_box(&mut self, c: &mut Canvas, reach: Rect, x: i32, y: i32, h: i32, on: bool, some: bool, act: Act) {
        let b = self.s(26);
        let r = rect(x, y + (h - b) / 2, b, b);
        if on {
            c.round(r, self.s(6), ACCENT);
            c.icon(r, Icon::Check, self.s(20), WHITE);
        } else {
            c.ring(r, self.s(6), self.s(2).max(1), 0x555C6B, BG);
            if some {
                c.round(r.inset(self.s(8)), self.s(2), ACCENT);
            }
        }
        self.hits.push((reach, act));
    }

    /// A line found: its number, its text, and the new text beside the old.
    fn draw_line(&mut self, c: &mut Canvas, r: Rect, j: &Job, l: &Line, with: Option<&Template>) {
        let size = self.s(20);
        let cell = self.mono.cell(size);
        let base = r.y + (r.h + size * 7 / 10) / 2;
        let number = count(l.no + 1);
        let nx = r.x + self.s(154);
        for (i, d) in number.chars().rev().enumerate() {
            self.mono.put(c, nx - ((i + 1) as f32 * cell) as i32, base, d, size, 0x6B7282);
        }
        let left = nx + self.s(16);
        let mut col = 0;
        let room = ((r.right() - left) as f32 / cell) as usize;
        let mut put = |app: &mut App, c: &mut Canvas, t: &str, paper: Option<u32>, ink: u32, struck: bool| {
            for ch in t.chars() {
                if col >= room {
                    return;
                }
                let w = if ch == '\t' { TAB - col % TAB } else { 1 };
                let x = left + (col as f32 * cell) as i32;
                let b = rect(x, r.y + r.h / 8, left + ((col + w) as f32 * cell) as i32 - x, r.h - r.h / 4);
                if let Some(p) = paper {
                    c.fill(b, p);
                }
                // (A line end in what was found or in the new text.)
                let ch = if ch == '\n' { '\u{21B5}' } else { ch };
                if !ch.is_whitespace() && !ch.is_control() {
                    app.mono.put(c, x, base, ch, size, ink);
                }
                if struck {
                    c.fill(rect(b.x, base - size * 3 / 10, b.w, (size / 14).max(1)), ink);
                }
                col += w;
            }
        };
        let mut from = 0;
        for &h in &l.hits {
            let (a, b) = (h.0 as usize - l.at, (h.1 as usize - l.at).min(l.text.len()));
            if a > l.text.len() || !l.text.is_char_boundary(b) {
                break;
            }
            put(self, c, &l.text[from..a], None, TEXT, false);
            let new = with.filter(|_| l.ticked).and_then(|w| j.preview(l, h, w));
            match new {
                Some(new) => {
                    put(self, c, &l.text[a..b], Some(OLD), OLD_INK, true);
                    put(self, c, &new, Some(NEW), NEW_INK, false);
                }
                None => put(self, c, &l.text[a..b], Some(HIT), TEXT, false),
            }
            from = b;
        }
        put(self, c, &l.text[from..], None, TEXT, false);
    }
}

/// Address `to` as one that lasts: `places` has the drives' names.
pub fn lasting(to: &str, places: &[crate::ui::Entry]) -> String {
    let Some((drive, folder)) = to.split_once('|').filter(|p| !p.1.contains('|')) else { return to.into() };
    let named = places.iter().find(|p| p.kind == crate::ui::Kind::Drive && p.to.strip_suffix('|') == Some(drive));
    named.map_or(to.into(), |d| format!("{}|{}|{folder}", d.name, d.date))
}

/// Heights: the line that sums up, a file's name, a line found.
const TOP: i32 = 52;
const HEAD: i32 = 50;
const ROW: i32 = 42;
