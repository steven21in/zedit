//! What opens over the window: Open and Save As, the question about unsaved work, a line's
//! number, and help with patterns.

use crate::canvas::{Canvas, Icon, Rect, rect};
use crate::field::Field;
use crate::panel::lasting;
use crate::ui::{Act, App, BUTTON, CARD, Entry, Focus, Host, Kind, PANEL, RED, ROW, WHITE, count, parent};
use crate::view::{ACCENT, DIM, TEXT};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// What comes after the question or the saving.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Then {
    Nothing,
    /// Close the tab.
    Close,
    /// Save the others that need it.
    SaveAll,
    /// That, then close the window.
    Quit,
}

pub struct Files {
    pub saving: bool,
    /// A folder is picked, not a file.
    pub pick: bool,
    pub then: Then,
    /// The folder shown ("" files opened lately).
    pub to: String,
    pub places: Vec<Entry>,
    pub rows: Vec<Entry>,
    pub chosen: Option<usize>,
    pub scroll: i32,
    pub name: Field,
    /// The name is taken: asked once whether to replace that file.
    pub sure: bool,
    pub error: String,
}

pub enum Sheet {
    Files(Files),
    Unsaved(Then),
    GoTo(Field),
    Help,
}

impl Files {
    /// Are the latest files one of the places?
    fn recent(&self) -> bool {
        !self.saving && !self.pick
    }
}

impl Sheet {
    pub fn name(&self) -> &'static str {
        match self {
            Sheet::Files(f) if f.saving => "save",
            Sheet::Files(f) if f.pick => "folder",
            Sheet::Files(_) => "open",
            Sheet::Unsaved(_) => "unsaved",
            Sheet::GoTo(_) => "goto",
            Sheet::Help => "help",
        }
    }

    pub fn field(&mut self) -> Option<&mut Field> {
        match self {
            Sheet::Files(f) if f.saving => Some(&mut f.name),
            Sheet::GoTo(f) => Some(f),
            _ => None,
        }
    }

    pub fn field_ref(&self) -> Option<&Field> {
        match self {
            Sheet::Files(f) if f.saving => Some(&f.name),
            Sheet::GoTo(f) => Some(f),
            _ => None,
        }
    }
}

/// Patterns to pick from: what each finds, what replaces it (when that is part of it).
const SAMPLES: [(&str, &str, &str); 12] = [
    (r"\d+", "", "A number"),
    (r"\bword\b", "", "A whole word"),
    (r"one|two", "", "One or the other"),
    (r"colou?r", "", "The u may be missing"),
    (r"^", "    ", "The start of every line: put spaces in"),
    (r"[ \t]+$", "", "Spaces at the end of lines"),
    (r"^\s*\n", "", "Empty lines"),
    (r#""([^"]*)""#, "'$1'", "Text in quotes, as group 1"),
    (r"(\d{4})-(\d\d)-(\d\d)", "$3/$2/$1", "A date, turned around with groups"),
    (r"(\w+), (\w+)", "$2 $1", "Swap two words"),
    (r"\b(\w+) \1\b", "$1", "A word written twice"),
    (r"(?<=\$)\d+", "", "Digits after a $, without the $"),
];

fn size(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} bytes"),
        1024..=1048575 => format!("{} KB", n / 1024),
        _ => format!("{}.{} MB", n >> 20, (n & 0xFFFFF) * 10 >> 20),
    }
}

impl App {
    pub(crate) fn open_files(&mut self, host: &mut dyn Host, saving: bool, then: Then) {
        let places = host.list("places").unwrap_or_default();
        let (place, name) = (self.tab().place.clone(), self.tab().name.clone());
        // Saving starts in the file's own folder, or the first place (Documents).
        let to = match (saving, place.is_empty()) {
            (false, _) => String::new(),
            (true, false) => place,
            (true, true) => places.first().map_or(String::new(), |p| p.to.clone()),
        };
        let mut field = Field::new(120).with(&name);
        // The name without its ending is selected, to type over.
        field.put(name.rfind('.').unwrap_or(name.len()), 0);
        self.sheet = Some(Sheet::Files(Files { saving, pick: false, then, to: String::new(), places, rows: vec![], chosen: None, scroll: 0, name: field, sure: false, error: String::new() }));
        self.focus = Focus::Sheet;
        self.go_folder(host, to);
    }

    /// Let the open sheet pick a folder, from `to` on.
    pub(crate) fn pick_folder(&mut self, host: &mut dyn Host, to: String) {
        if let Some(Sheet::Files(f)) = &mut self.sheet {
            f.pick = true;
        }
        self.go_folder(host, to);
    }

    fn go_folder(&mut self, host: &mut dyn Host, to: String) {
        let r = host.list(&to);
        let Some(Sheet::Files(f)) = &mut self.sheet else { return };
        (f.chosen, f.scroll, f.sure) = (None, 0, false);
        match r {
            Ok(mut rows) => {
                if f.pick {
                    rows.retain(|r| r.kind == Kind::Folder);
                }
                f.error = if f.pick && rows.is_empty() { "No folders in this one".into() } else if rows.is_empty() { "Nothing here".into() } else { String::new() };
                f.rows = rows;
            }
            Err(e) => {
                f.rows.clear();
                f.error = e;
            }
        }
        f.to = to;
        self.dirty = true;
    }

    pub(crate) fn sheet_typed(&mut self) {
        if let Some(Sheet::Files(f)) = &mut self.sheet {
            f.sure = false;
        }
    }

    pub(crate) fn sheet_arrow(&mut self, by: i32) {
        let row = self.s(56);
        if let Some(Sheet::Files(f)) = &mut self.sheet
            && !f.rows.is_empty()
        {
            let k = f.chosen.map_or(0, |k| (k as i32 + by).clamp(0, f.rows.len() as i32 - 1));
            f.chosen = Some(k as usize);
            f.scroll = f.scroll.clamp((k + 1) * row - row * 7, k * row).max(0);
        }
    }

    fn shut(&mut self) {
        self.sheet = None;
        self.focus = if self.panel.open { Focus::Find } else { Focus::Text };
        self.dirty = true;
    }

    /// Save every tab that needs it, one after the other.
    pub(crate) fn save_rest(&mut self, host: &mut dyn Host, then: Then) {
        while let Some(i) = self.tabs.iter().position(|t| t.doc.dirty()) {
            if !self.save(host, i, then) {
                return;
            }
        }
        self.quit |= then == Then::Quit;
    }

    fn go_on(&mut self, host: &mut dyn Host, then: Then) {
        match then {
            Then::Nothing => {}
            Then::Close => self.drop_tab(self.cur),
            t => self.save_rest(host, t),
        }
    }

    pub(crate) fn sheet_act(&mut self, host: &mut dyn Host, a: Act) {
        if matches!(a, Act::Cancel) {
            return self.shut();
        }
        match (&mut self.sheet, a) {
            (Some(Sheet::Files(f)), Act::Place(i)) => {
                let to = if i == 0 && f.recent() { Some(String::new()) } else { f.places.get(i - f.recent() as usize).map(|p| p.to.clone()) };
                if let Some(to) = to {
                    self.go_folder(host, to);
                }
            }
            (Some(Sheet::Files(f)), Act::UpFolder) => {
                if let Some(to) = parent(&f.to) {
                    self.go_folder(host, to);
                }
            }
            (Some(Sheet::Files(f)), Act::Row(i)) => {
                let Some(e) = f.rows.get(i).cloned() else { return };
                if matches!(e.kind, Kind::Folder | Kind::Drive) {
                    return self.go_folder(host, e.to);
                }
                if f.saving {
                    // Its name, for the new file.
                    f.name.set(&e.name);
                    f.sure = false;
                } else if f.chosen == Some(i) {
                    self.shut();
                    self.open(host, &e.to, &e.name);
                    return;
                }
                if let Some(Sheet::Files(f)) = &mut self.sheet {
                    f.chosen = Some(i);
                }
            }
            (Some(Sheet::Files(f)), Act::Yes) if f.pick => {
                let to = f.chosen.and_then(|i| f.rows.get(i)).map_or(&f.to, |e| &e.to);
                self.panel.to = lasting(to, &f.places);
                self.shut();
            }
            (Some(Sheet::Files(f)), Act::Yes) if !f.saving => {
                if let Some(e) = f.chosen.and_then(|i| f.rows.get(i)).cloned() {
                    if matches!(e.kind, Kind::Folder | Kind::Drive) {
                        return self.go_folder(host, e.to);
                    }
                    self.shut();
                    self.open(host, &e.to, &e.name);
                }
            }
            (Some(Sheet::Files(f)), Act::Yes) => {
                let mut name = f.name.trim().to_string();
                if name.is_empty() || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || name.ends_with('.') {
                    f.error = "A name can't be empty or have \\ / : * ? \" < > | in it".into();
                    return;
                }
                if !name.contains('.') {
                    name.push_str(".txt");
                    f.name.set(&name);
                }
                let taken = f.rows.iter().any(|r| r.kind != Kind::Folder && r.name.eq_ignore_ascii_case(&name));
                let (to, then) = (f.to.clone(), f.then);
                let own = self.tabs[self.cur].place.eq_ignore_ascii_case(&to) && self.tabs[self.cur].name.eq_ignore_ascii_case(&name);
                if taken && !f.sure && !own {
                    f.sure = true;
                    return;
                }
                let over = f.sure || own;
                if self.write(host, self.cur, &to, &name, over) {
                    self.shut();
                    self.go_on(host, then);
                } else if let (Some(Sheet::Files(f)), Some(n)) = (&mut self.sheet, self.note.take()) {
                    f.error = n.0;
                }
            }
            (Some(Sheet::Unsaved(then)), Act::Yes) => {
                let then = *then;
                self.shut();
                if then == Then::Quit {
                    self.save_rest(host, then);
                } else if self.save(host, self.cur, then) {
                    self.go_on(host, then);
                }
            }
            (Some(Sheet::Unsaved(then)), Act::No) => {
                let then = *then;
                self.shut();
                if then == Then::Quit { self.quit = true } else { self.drop_tab(self.cur) }
            }
            (Some(Sheet::GoTo(f)), Act::Yes) => {
                let n: usize = f.parse().unwrap_or(1);
                self.shut();
                let d = &mut self.tab().doc;
                let at = d.line_start(n.max(1) - 1);
                d.put(at, at);
                let (cur, app) = (self.cur, self);
                app.go_tab(cur);
            }
            (Some(Sheet::Help), Act::Sample(i)) => {
                let Some(&(find, with, _)) = SAMPLES.get(i) else { return };
                self.shut();
                self.bar.find.set(find);
                self.bar.with.set(with);
                (self.bar.open, self.bar.replace, self.bar.query.regex) = (!self.panel.open || self.bar.open, true, true);
                self.use_sample();
            }
            (Some(Sheet::Help), Act::Yes) => self.shut(),
            _ => {}
        }
    }

    pub(crate) fn draw_sheet(&mut self, c: &mut Canvas, room: Rect) {
        let Some(sheet) = self.sheet.take() else { return };
        c.wash(rect(0, 0, self.w, self.h).and(room), 0, 120);
        self.hits.push((rect(0, 0, self.w, room.h), Act::Nothing));
        let mid = |w: i32, h: i32| rect((room.w - w) / 2, ((room.h - h) / 2).max(4), w, h.min(room.h - 8));
        let (pad, bh) = (self.s(26), self.s(54));
        let title = |a: &App, c: &mut Canvas, r: Rect, t: &str| {
            c.round(r, a.s(20), CARD);
            c.line(rect(r.x + pad, r.y + a.s(18), r.w - 2 * pad, a.s(36)), t, a.s(25), true, WHITE);
        };
        match &sheet {
            Sheet::Files(f) => {
                let r = mid((room.w - self.s(80)).min(self.s(1160)), self.s(780));
                title(self, c, r, if f.saving { "Save As" } else if f.pick { "Look in" } else { "Open" });
                self.sheet = Some(sheet);
                self.draw_files(c, r);
                return;
            }
            Sheet::Unsaved(then) => {
                let r = mid(self.s(660), self.s(226));
                let n = self.tabs.iter().filter(|t| t.doc.dirty()).count();
                let many = *then == Then::Quit && n > 1;
                let name = if many { format!("Save the changes in {n} files?") } else { format!("Save the changes in {}?", self.tabs[self.cur].name) };
                title(self, c, r, &name);
                c.line(rect(r.x + pad, r.y + self.s(66), r.w - 2 * pad, self.s(34)), "They are lost if you don't save them.", self.s(20), false, DIM);
                let y = r.bottom() - pad - bh;
                let w = (r.w - 2 * pad - 2 * self.s(14)) / 3;
                self.button(c, rect(r.x + pad, y, w, bh), "Don't Save", Act::No, RED, WHITE);
                self.button(c, rect(r.x + pad + w + self.s(14), y, w, bh), "Cancel", Act::Cancel, BUTTON, WHITE);
                self.button(c, rect(r.right() - pad - w, y, w, bh), if many { "Save All" } else { "Save" }, Act::Yes, ACCENT, WHITE);
            }
            Sheet::GoTo(_) => {
                let r = mid(self.s(520), self.s(232));
                title(self, c, r, &format!("Go to line (1 to {})", count(self.tabs[self.cur].doc.lines())));
                self.sheet = Some(sheet);
                self.draw_field(c, rect(r.x + pad, r.y + self.s(72), r.w - 2 * pad, self.s(50)), Act::SheetField, None, true);
                let (y, w) = (r.bottom() - pad - bh, (r.w - 2 * pad - self.s(14)) / 2);
                self.button(c, rect(r.x + pad, y, w, bh), "Cancel", Act::Cancel, BUTTON, WHITE);
                self.button(c, rect(r.right() - pad - w, y, w, bh), "Go", Act::Yes, ACCENT, WHITE);
                return;
            }
            Sheet::Help => {
                let r = mid(self.s(1060), self.s(800));
                title(self, c, r, "Patterns (regex)");
                let row = ((r.h - self.s(72) - pad - bh - self.s(52)) / SAMPLES.len() as i32).min(self.s(52));
                let mut y = r.y + self.s(66);
                for (i, (find, with, what)) in SAMPLES.iter().enumerate() {
                    let b = rect(r.x + self.s(14), y, r.w - self.s(28), row);
                    if i % 2 == 0 {
                        c.round(b, self.s(8), PANEL);
                    }
                    c.line(rect(b.x + self.s(14), y, self.s(320), row), find, self.s(21), true, 0xE6D27A);
                    if !with.trim().is_empty() {
                        c.line(rect(b.x + self.s(340), y, self.s(150), row), with, self.s(21), true, 0x6CD9F0);
                    }
                    c.line(rect(b.x + self.s(500), y, b.w - self.s(510), row), what, self.s(20), false, TEXT);
                    self.hits.push((b, Act::Sample(i)));
                    y += row;
                }
                c.line(rect(r.x + pad, y + self.s(8), r.w - 2 * pad, self.s(34)), "Tap one to try it. In the replacement $1 is the first group in ( ), $0 all of it, \\n a new line.", self.s(19), false, DIM);
                self.button(c, rect(r.right() - pad - self.s(180), r.bottom() - pad - bh, self.s(180), bh), "Close", Act::Cancel, BUTTON, WHITE);
            }
        }
        self.sheet = Some(sheet);
    }

    fn draw_files(&mut self, c: &mut Canvas, r: Rect) {
        let Some(Sheet::Files(mut f)) = self.sheet.take() else { return };
        let (pad, bh, row) = (self.s(26), self.s(54), self.s(56));
        let foot = if f.saving { self.s(84) } else { self.s(80) } + pad / 2;
        let left = rect(r.x + pad / 2, r.y + self.s(68), self.s(250), r.h - self.s(68) - foot);
        // Places.
        let mut names: Vec<(String, Icon, bool)> = f.places.iter().map(|p| (p.name.clone(), if p.kind == Kind::Drive { Icon::Drive } else { Icon::Folder }, p.to == f.to)).collect();
        if f.recent() {
            names.insert(0, ("Recent".into(), Icon::Star, f.to.is_empty()));
        }
        let was = c.clip;
        c.clip = left;
        for (i, (name, icon, on)) in names.iter().enumerate() {
            let b = rect(left.x, left.y + i as i32 * (row - self.s(6)), left.w, row - self.s(6));
            if *on {
                c.round(b, self.s(10), ROW);
            }
            c.icon(rect(b.x + self.s(8), b.y, self.s(34), b.h), *icon, self.s(24), if *on { WHITE } else { 0x8AB4F0 });
            c.line(rect(b.x + self.s(50), b.y, b.w - self.s(56), b.h), name, self.s(20), false, TEXT);
            self.hits.push((b.and(left), Act::Place(i)));
        }
        // The folder's files.
        let list = rect(left.right() + self.s(16), left.y, r.right() - pad / 2 - left.right() - self.s(16), left.h);
        c.clip = was;
        let mut body = list;
        if !f.to.is_empty() {
            let h = self.s(44);
            let path = f.to.rsplit_once('|').map_or("", |p| p.1);
            let up = rect(list.x, list.y - self.s(4), h, h);
            if !path.is_empty() {
                c.icon(up, Icon::Up, self.s(24), TEXT);
                self.hits.push((up, Act::UpFolder));
            }
            let path = if path.is_empty() { "The drive's top folder".into() } else { path.replace('/', " > ") };
            c.line(rect(up.right() + self.s(8), up.y, list.w - h, h), &path, self.s(20), true, TEXT);
            body = rect(list.x, up.bottom() + self.s(4), list.w, list.bottom() - up.bottom() - self.s(4));
        }
        c.round(body, self.s(12), PANEL);
        c.clip = body;
        let max = (f.rows.len() as i32 * row - body.h).max(0);
        self.set_list_max(max);
        f.scroll = f.scroll.min(max);
        for (i, e) in f.rows.iter().enumerate() {
            let b = rect(body.x, body.y + i as i32 * row - f.scroll, body.w, row);
            if b.bottom() <= body.y || b.y >= body.bottom() {
                continue;
            }
            if f.chosen == Some(i) {
                c.round(b.inset(self.s(3)), self.s(10), ROW);
            }
            let folder = matches!(e.kind, Kind::Folder | Kind::Drive);
            c.icon(rect(b.x + self.s(12), b.y, self.s(34), row), if folder { Icon::Folder } else { Icon::Page }, self.s(24), 0x8AB4F0);
            let ink = if f.saving && !folder { DIM } else { TEXT };
            c.line(rect(b.x + self.s(58), b.y, b.w - self.s(420), row), &e.name, self.s(20), false, ink);
            c.line(rect(b.right() - self.s(340), b.y, self.s(200), row), &e.date, self.s(18), false, DIM);
            if !folder {
                c.right_text(rect(b.right() - self.s(150), b.y, self.s(134), row), &size(e.size), self.s(18), false, DIM);
            }
            self.hits.push((b.and(body), Act::Row(i)));
        }
        c.clip = was;
        let y = r.bottom() - pad - bh + self.s(8);
        if !f.error.is_empty() {
            if f.rows.is_empty() {
                c.centred(body, &f.error, self.s(20), false, DIM);
            } else {
                c.line(rect(r.x + self.s(180), r.y + self.s(18), r.w - self.s(200), self.s(36)), &f.error, self.s(19), false, 0xFF9A9E);
            }
        }
        let w = self.s(160);
        let (yes, paper) = if f.sure { ("Replace", RED) } else if f.saving { ("Save", ACCENT) } else if f.pick { ("Search Here", ACCENT) } else { ("Open", if f.chosen.is_some() { ACCENT } else { BUTTON }) };
        let sure = f.sure;
        let saving = f.saving;
        self.sheet = Some(Sheet::Files(f));
        self.button(c, rect(r.right() - pad - w, y, w, bh), yes, Act::Yes, paper, WHITE);
        self.button(c, rect(r.right() - pad - 2 * w - self.s(14), y, w, bh), "Cancel", Act::Cancel, BUTTON, WHITE);
        if sure {
            c.line(rect(r.x + self.s(180), r.y + self.s(18), r.w - self.s(200), self.s(36)), "A file with this name is already there. Replace it?", self.s(20), false, 0xFFB020);
        }
        if saving {
            let x = r.x + pad;
            c.line(rect(x, y, self.s(70), bh), "Name", self.s(20), false, DIM);
            self.draw_field(c, rect(x + self.s(74), y, r.right() - pad - 2 * w - self.s(28) - x - self.s(74), bh), Act::SheetField, None, true);
        }
    }
}
