//! The window: tabs, find bar, side panel, text, status line; touches and keys.

use crate::canvas::{Canvas, Fonts, Icon, Rect, rect};
use crate::doc::{Block, Case, Coding, Doc, Ends};
use crate::field::{self, CTRL, Clip, Edit, Field, SHIFT, To, spot_line};
use crate::find::{Finder, Query, Search, Template};
use crate::keys::{self, Cap, Key};
use crate::mono::Mono;
use crate::panel::Panel;
use crate::sheets::{Sheet, Then};
use crate::syntax::Code;
use crate::view::{ACCENT, BG, DIM, Look, Marks, Metrics, TEXT, Tab};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

pub const BAR: u32 = 0x1C2029;
pub const PANEL: u32 = 0x171A22;
pub const CARD: u32 = 0x232733;
pub const BUTTON: u32 = 0x343A48;
pub const FIELD: u32 = 0x12151C;
pub const EDGE: u32 = 0x3A404D;
pub const ROW: u32 = 0x0A4F99;
pub const UNSAVED: u32 = 0xFF9F0A;
pub const RED: u32 = 0xE5484D;
pub const WHITE: u32 = 0xFFFFFF;
/// The colours of a pattern's groups, in it and in the replacement.
const GROUPS: [u32; 4] = [0xE6D27A, 0x6CD9F0, 0xFF7AB6, 0x9FE08A];

/// A row of a list of files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    pub size: u64,
    pub date: String,
    pub name: String,
    /// The folder it leads to; of a file, the one it is in.
    pub to: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Drive,
    File,
    /// A file opened or saved lately.
    Recent,
    /// A program, a picture...: a file that holds no text.
    Other,
}

impl Entry {
    /// From the desktop's "kind, size, date, name, address", tabs between.
    pub fn from_line(l: &str) -> Option<Entry> {
        let mut p = l.splitn(5, '\t');
        let kind = match p.next()? {
            "folder" => Kind::Folder,
            "drive" => Kind::Drive,
            "recent" => Kind::Recent,
            "other" => Kind::Other,
            _ => Kind::File,
        };
        Some(Entry { kind, size: p.next()?.parse().ok()?, date: p.next()?.into(), name: p.next()?.into(), to: p.next()?.into() })
    }
}

/// What the desktop does for the window.
pub trait Host {
    /// The folder at an address; "" files opened lately, "places" where to look.
    fn list(&mut self, to: &str) -> Result<Vec<Entry>, String>;
    /// A file, and the lasting name of the folder it is in. `quiet`: it isn't one the person
    /// opened, so it doesn't go among the latest ones.
    fn read(&mut self, to: &str, name: &str, quiet: bool) -> Result<(String, Vec<u8>), String>;
    /// Write a file; `over`: one with that name may be replaced. Returns as `read` does.
    fn save(&mut self, to: &str, name: &str, over: bool, data: &[u8], quiet: bool) -> Result<String, String>;
    /// Everything in a folder, for a search: folders first, all by lasting addresses.
    fn walk(&mut self, to: &str) -> Result<Vec<Entry>, String>;
    /// Get ready to read row `k` of the folder walked last. How long it is.
    fn look(&mut self, k: usize) -> Option<usize>;
    /// Its bytes from `at` on.
    fn look_read(&mut self, at: usize, out: &mut [u8]) -> bool;
    fn copy(&mut self, t: &str);
    fn paste(&mut self) -> Option<String>;
    /// Keep the settings, and get those kept.
    fn keep(&mut self, t: &str);
    fn kept(&mut self) -> String;
    fn now(&mut self) -> u64;
    /// For the on-screen keyboard: the list of words, a number with what the person wants
    /// (its low byte, `words::SUGGEST`...) that changes with the words learned, those, and
    /// one more to learn. (Without a desktop there is none of it.)
    fn words(&mut self) -> &'static [u8] {
        &[]
    }
    fn typing(&mut self) -> u64 {
        0
    }
    fn learned(&mut self) -> String {
        String::new()
    }
    fn learn(&mut self, _line: &str) {}
    /// The window's pixels, w * h of them.
    fn px(&mut self) -> &mut [u32];
    /// This part of them changed.
    fn present(&mut self, r: Rect);
}

struct Board<'a>(&'a mut dyn Host);
impl Clip for Board<'_> {
    fn get(&mut self) -> Option<String> {
        self.0.paste()
    }
    fn set(&mut self, t: &str) {
        self.0.copy(t);
    }
}

/// The menu commands, in the order the desktop knows them (src/editapp.rs).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    New,
    Open,
    Save,
    SaveAs,
    SaveAll,
    CloseTab,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Find,
    Replace,
    FindNext,
    FindPrevious,
    GoTo,
    Wrap,
    Side,
    ZoomIn,
    ZoomOut,
    ZoomNormal,
    WindowsEnds,
    UnixEnds,
    Utf8,
    PatternHelp,
    FindInFiles,
    Column,
    Upper,
    Lower,
    Title,
    SortUp,
    SortDown,
    Doubles,
    Mark,
    NextMark,
    PreviousMark,
    ClearMarks,
    Bracket,
    Split,
    OtherSide,
}

impl Cmd {
    #[rustfmt::skip]
    pub const ALL: [Cmd; 41] = [
        Cmd::New, Cmd::Open, Cmd::Save, Cmd::SaveAs, Cmd::SaveAll, Cmd::CloseTab, Cmd::Undo, Cmd::Redo, Cmd::Cut, Cmd::Copy, Cmd::Paste,
        Cmd::SelectAll, Cmd::Find, Cmd::Replace, Cmd::FindNext, Cmd::FindPrevious, Cmd::GoTo, Cmd::Wrap, Cmd::Side, Cmd::ZoomIn, Cmd::ZoomOut,
        Cmd::ZoomNormal, Cmd::WindowsEnds, Cmd::UnixEnds, Cmd::Utf8, Cmd::PatternHelp, Cmd::FindInFiles, Cmd::Column, Cmd::Upper,
        Cmd::Lower, Cmd::Title, Cmd::SortUp, Cmd::SortDown, Cmd::Doubles, Cmd::Mark, Cmd::NextMark, Cmd::PreviousMark, Cmd::ClearMarks, Cmd::Bracket,
        Cmd::Split, Cmd::OtherSide,
    ];
}

/// What can be tapped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Nothing,
    /// A word suggested over the keyboard.
    Offer(usize),
    Text,
    Gutter,
    /// Left of the line numbers, where bookmarks are.
    Mark,
    /// The side of Split View that isn't typed in.
    Other,
    Thumb,
    /// An end of what is selected, to drag (true: the last one).
    Handle(bool),
    Do(Cmd),
    Tab(usize),
    CloseTab(usize),
    FindField,
    WithField,
    Case,
    Word,
    Regex,
    CloseFind,
    More,
    Replace,
    ReplaceAll,
    Within,
    AllFiles,
    Preview,
    /// A row of the side panel's folder.
    File(usize),
    Key(Key),
    // In Find in Files:
    ClosePanel,
    /// Search, or stop.
    Look,
    ReplaceTicked,
    Browse,
    TypesField,
    Inside,
    Skip,
    Unsaved,
    TickAll,
    TickFile(usize),
    /// A line found: its file and place in it.
    TickLine(usize, usize),
    Hit(usize, usize),
    // In a sheet:
    SheetField,
    Row(usize),
    Place(usize),
    UpFolder,
    Yes,
    No,
    Cancel,
    Sample(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    Text,
    Find,
    With,
    /// The kinds of files in Find in Files, and the lines found.
    Types,
    Results,
    Sheet,
}

/// What a finger that is down does when it moves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Drag {
    /// It may still be a tap.
    Tap,
    Scroll,
    /// Selecting, by whole words if it began on a double tap.
    Select(bool),
    Thumb,
    Handle(bool),
    Field,
    List,
    Tabs,
    Done,
}

struct Press {
    slot: u32,
    act: Act,
    drag: Drag,
    from: (i32, i32),
    last: (i32, i32),
    at: u64,
    moved: u64,
    speed: f32,
    /// When a held key does its thing again.
    again: u64,
    /// How far below the letter it means the finger is.
    lift: i32,
}

/// The find bar.
pub struct Bar {
    pub open: bool,
    pub replace: bool,
    pub find: Field,
    pub with: Field,
    pub query: Query,
    pub preview: bool,
    pub all: bool,
    /// Only inside this part of the text.
    pub within: Option<Range<usize>>,
    finder: Option<Finder>,
    pub error: String,
    template: Template,
    /// Go to the first match from here on, once it is found.
    jump: Option<usize>,
}

impl Bar {
    fn marks(&self) -> Option<Marks<'_>> {
        let finder = self.finder.as_ref().filter(|_| self.open)?;
        let with = (self.replace && self.preview && self.error.is_empty()).then_some(&self.template);
        Some(Marks { finder, with })
    }
}

pub struct App {
    pub(crate) w: i32,
    pub(crate) h: i32,
    /// Thousandths: 1000 on the Surface's screen.
    unit: i32,
    pub(crate) fonts: Fonts,
    pub(crate) mono: Mono,
    pub tabs: Vec<Tab>,
    pub cur: usize,
    /// Split View: two sides, each with a tab (the same one, or another).
    split: bool,
    /// The tab on the side that isn't typed in, and whether the one that is, is the right.
    other: usize,
    right: bool,
    /// Column Selection is on: dragging and Shift select a block.
    column: bool,
    /// The corner of the block that stays where it is while the other is dragged.
    corner: (usize, usize),
    /// What was last copied from a block, to paste it as one.
    rows: String,
    pub bar: Bar,
    pub panel: Panel,
    pub(crate) hits: Vec<(Rect, Act)>,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) focus: Focus,
    press: Option<Press>,
    pub(crate) fling: Option<(Drag, f32, u64)>,
    /// The last tap: when, where, how many in a row.
    taps: (u64, i32, i32, u32),
    /// The keys on the screen, their page, and Shift.
    pub(crate) keys: bool,
    page: u8,
    shift: bool,
    /// What suggests words over them, and the number it was told last (`Host::typing`).
    pub(crate) words: words::Helper<'static>,
    /// Where words are typed without them, for the desktop's suggestions (`Field::spot`).
    spot: String,
    pub(crate) told: u64,
    /// Selected by a finger: show the ends to drag, and Cut, Copy, Paste.
    pub(crate) handles: bool,
    pub(crate) pill: bool,
    pub(crate) dirty: bool,
    /// The caret was moved: bring it into view.
    pub(crate) show: bool,
    /// When something was typed or tapped last.
    used: u64,
    blink: bool,
    pub(crate) note: Option<(String, u64)>,
    size: i32,
    wrap: bool,
    side: bool,
    side_scroll: i32,
    tab_scroll: i32,
    folder: (String, Vec<Entry>),
    m: Metrics,
    list_max: i32,
    side_max: i32,
    tab_max: i32,
    pub(crate) groups: u32,
    names: u32,
    /// What is on the screen, to find what changed.
    shown: Vec<u32>,
    fresh: bool,
    pub quit: bool,
}

const SIZE: i32 = 24;
const HOLD_MS: u64 = 450;

/// 1234567 as "1,234,567".
pub fn count(n: usize) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A colour for each letter of a pattern: its groups, each in its own.
fn pattern_inks(p: &str) -> Vec<u32> {
    let (mut open, mut n) = (Vec::new(), 0);
    let (mut class, mut escaped) = (false, false);
    let letters: Vec<char> = p.chars().collect();
    let mut out = Vec::new();
    for (i, &c) in letters.iter().enumerate() {
        let mut ink = open.iter().rev().find_map(|o: &Option<u32>| *o).unwrap_or(TEXT);
        if !escaped && !class && c == '(' {
            let named = letters.get(i + 1) == Some(&'?') && !(letters.get(i + 2) == Some(&'<') && !matches!(letters.get(i + 3), Some('=' | '!')));
            open.push((!named).then(|| {
                n += 1;
                GROUPS[(n - 1) % GROUPS.len()]
            }));
            ink = open.iter().rev().find_map(|o| *o).unwrap_or(TEXT);
        } else if !escaped && !class && c == ')' {
            open.pop();
        } else if !escaped && matches!(c, '[' | ']') {
            class = c == '[';
        }
        escaped = c == '\\' && !escaped;
        out.push(ink);
    }
    out
}

fn template_inks(p: &str) -> Vec<u32> {
    let c: Vec<char> = p.chars().collect();
    (0..c.len())
        .map(|i| {
            let digit = |k: usize| c.get(k).and_then(|c| c.to_digit(10)).filter(|&d| d > 0);
            let sign = |k: usize| matches!(c.get(k), Some('$' | '\\'));
            let n = if sign(i) { digit(i + 1) } else if i > 0 && sign(i - 1) { digit(i) } else { None };
            n.map_or(TEXT, |n| GROUPS[(n as usize - 1) % GROUPS.len()])
        })
        .collect()
}

impl App {
    /// `short`: the shorter side of the screen in pixels.
    pub fn new(host: &mut dyn Host, short: i32) -> App {
        let bar = Bar {
            open: false,
            replace: false,
            find: Field::new(2000),
            with: Field::new(2000),
            query: Query::default(),
            preview: true,
            all: false,
            within: None,
            finder: None,
            error: String::new(),
            template: Template::new("", false),
            jump: None,
        };
        let mut a = App {
            w: 1,
            h: 1,
            unit: (short * 1000 / 1200).clamp(500, 3000),
            fonts: Fonts::new(),
            mono: Mono::default(),
            tabs: vec![],
            cur: 0,
            split: false,
            other: 0,
            right: false,
            column: false,
            corner: (0, 0),
            rows: String::new(),
            bar,
            panel: Panel::new(),
            hits: vec![],
            sheet: None,
            focus: Focus::Text,
            press: None,
            fling: None,
            taps: (0, 0, 0, 0),
            keys: false,
            page: keys::LETTERS,
            shift: false,
            words: words::Helper::default(),
            spot: String::new(),
            told: u64::MAX,
            handles: false,
            pill: false,
            dirty: true,
            show: false,
            used: 0,
            blink: true,
            note: None,
            size: SIZE,
            wrap: false,
            side: true,
            side_scroll: 0,
            tab_scroll: 0,
            folder: (String::new(), vec![]),
            m: Metrics::default(),
            list_max: 0,
            side_max: 0,
            tab_max: 0,
            groups: 0,
            names: 0,
            shown: vec![],
            fresh: true,
            quit: false,
        };
        for l in host.kept().lines() {
            let Some((k, v)) = l.split_once(' ') else { continue };
            match k {
                "size" => a.size = v.parse().unwrap_or(SIZE).clamp(12, 72),
                "wrap" => a.wrap = v == "1",
                "side" => a.side = v == "1",
                "case" => a.bar.query.case = v == "1",
                "word" => a.bar.query.word = v == "1",
                "regex" => a.bar.query.regex = v == "1",
                "preview" => a.bar.preview = v == "1",
                "types" => a.panel.types.set(v),
                "inside" => a.panel.inside = v == "1",
                "skip" => a.panel.skip = v == "1",
                "unsaved" => a.panel.unsaved = v == "1",
                _ => {}
            }
        }
        a.blank();
        a
    }

    pub(crate) fn keep(&self, host: &mut dyn Host) {
        let q = &self.bar.query;
        let b = |v: bool| v as u8;
        host.keep(&format!(
            "size {}\nwrap {}\nside {}\ncase {}\nword {}\nregex {}\npreview {}\ninside {}\nskip {}\nunsaved {}\ntypes {}\n",
            self.size, b(self.wrap), b(self.side), b(q.case), b(q.word), b(q.regex), b(self.bar.preview), b(self.panel.inside), b(self.panel.skip), b(self.panel.unsaved), &*self.panel.types
        ));
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        (self.w, self.h) = (w, h);
        (self.dirty, self.show, self.fresh) = (true, true, true);
    }

    /// Another look: draw everything again.
    pub fn redraw(&mut self) {
        (self.dirty, self.fresh) = (true, true);
    }

    pub(crate) fn s(&self, v: i32) -> i32 {
        v * self.unit / 1000
    }

    pub fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.cur]
    }

    pub(crate) fn say(&mut self, host: &mut dyn Host, t: impl Into<String>) {
        self.note = Some((t.into(), host.now() + 5000));
        self.dirty = true;
    }

    // ---- tabs and files ----

    /// A new, empty tab.
    fn blank(&mut self) {
        self.names += 1;
        let name = if self.names == 1 { "Untitled.txt".to_string() } else { format!("Untitled {}.txt", self.names) };
        self.tabs.push(Tab::new(Doc::default(), name, String::new()));
        self.go_tab(self.tabs.len() - 1);
    }

    pub fn go_tab(&mut self, i: usize) {
        self.set_tab(i.min(self.tabs.len() - 1));
        self.focus = Focus::Text;
        self.panel.open = false;
        (self.handles, self.pill, self.fling, self.bar.jump, self.bar.within) = (false, false, None, None, None);
        (self.dirty, self.show) = (true, true);
    }

    /// Show tab `i` on this side.
    fn set_tab(&mut self, i: usize) {
        if self.split && self.cur == self.other && i != self.cur {
            // It stays on the other side, as it is there.
            let t = &mut self.tabs[self.cur];
            t.swap_pin();
            t.doc.pin = None;
        }
        self.cur = i;
        self.pin();
    }

    /// Both sides show the same tab: from here on each has its own caret and place in it.
    fn pin(&mut self) {
        let t = &mut self.tabs[self.cur];
        if self.split && self.cur == self.other && t.doc.pin.is_none() {
            t.pin();
        }
    }

    fn set_split(&mut self, on: bool) {
        (self.split, self.other, self.right) = (on, self.cur, false);
        for t in &mut self.tabs {
            t.doc.pin = None;
        }
        self.pin();
        self.changed();
    }

    /// Type on the other side from now on.
    fn flip(&mut self) {
        if self.cur == self.other {
            self.tabs[self.cur].swap_pin();
        } else {
            core::mem::swap(&mut self.cur, &mut self.other);
        }
        self.right = !self.right;
        let l = self.layout();
        self.m = self.metrics(&l, self.right);
        self.dirty = true;
    }

    fn other_side(&mut self) {
        self.flip();
        self.focus = Focus::Text;
        (self.handles, self.pill, self.fling, self.bar.jump, self.bar.within) = (false, false, None, None, None);
    }

    /// Open the file `name` of folder `to`.
    pub fn open(&mut self, host: &mut dyn Host, to: &str, name: &str) -> bool {
        let same = |t: &Tab, place: &str| t.place.eq_ignore_ascii_case(place) && t.name.eq_ignore_ascii_case(name) && !place.is_empty();
        if let Some(i) = self.tabs.iter().position(|t| same(t, to)) {
            self.go_tab(i);
            return true;
        }
        self.say(host, format!("Opening {name}..."));
        self.draw(host);
        self.note = None;
        let (place, data) = match host.read(to, name, false) {
            Ok(r) => r,
            Err(e) => {
                self.say(host, e);
                return false;
            }
        };
        if let Some(i) = self.tabs.iter().position(|t| same(t, &place)) {
            self.go_tab(i);
            return true;
        }
        let odd = data.iter().take(8192).any(|b| *b == 0) && !data.starts_with(&[0xFF, 0xFE]) && !data.starts_with(&[0xFE, 0xFF]);
        let Some(doc) = Doc::open(data) else {
            self.say(host, format!("{name} isn't a text file that can be saved again as it is, so it stays closed."));
            return false;
        };
        let t = Tab::new(doc, name.into(), place);
        // An empty tab nobody used makes room.
        if self.tabs[self.cur].place.is_empty() && self.tabs[self.cur].doc.is_empty() && !self.tabs[self.cur].doc.dirty() {
            self.tabs[self.cur] = t;
            self.pin();
            self.go_tab(self.cur);
        } else {
            self.tabs.push(t);
            self.go_tab(self.tabs.len() - 1);
        }
        if odd {
            self.say(host, "This doesn't look like a text file. Changing it may break it.");
        }
        self.search_again();
        true
    }

    /// The file just opened was open before the desktop ended this program: back to where
    /// it was, `top` its first line shown and `line` the caret's.
    pub fn back_to(&mut self, top: usize, line: usize) {
        let t = &mut self.tabs[self.cur];
        let to = line.min(t.doc.lines().saturating_sub(1)) as isize - t.doc.line_of(t.doc.at()) as isize;
        t.doc.go_lines(to, false);
        t.top = top.min(t.doc.lines().saturating_sub(1));
    }

    /// The desktop couldn't hand over the file Files asked for.
    pub fn failed(&mut self, host: &mut dyn Host, e: String) {
        self.say(host, e);
    }

    /// Save tab `i`. False: it needs a name first (its sheet is open), or it failed.
    pub(crate) fn save(&mut self, host: &mut dyn Host, i: usize, then: Then) -> bool {
        let t = &self.tabs[i];
        if t.place.is_empty() {
            self.set_tab(i);
            self.open_files(host, true, then);
            return false;
        }
        let (place, name) = (t.place.clone(), t.name.clone());
        self.write(host, i, &place, &name, true)
    }

    pub(crate) fn write(&mut self, host: &mut dyn Host, i: usize, to: &str, name: &str, over: bool) -> bool {
        let was = self.tabs[i].doc.coding;
        let data = self.tabs[i].doc.bytes();
        match host.save(to, name, over, &data, false) {
            Ok(place) => {
                let t = &mut self.tabs[i];
                if t.name != name {
                    t.code = Code::new(name);
                }
                (t.place, t.name) = (place, name.into());
                t.doc.saved();
                self.folder.0.clear(); // (look again: there may be a new file)
                let how = if self.tabs[i].doc.coding != was { ", now as UTF-8 because of the new letters" } else { "" };
                self.say(host, format!("Saved {name}{how}"));
                true
            }
            Err(e) => {
                self.tabs[i].doc.coding = was;
                self.say(host, e);
                false
            }
        }
    }

    /// Close tab `i`; asks first if it isn't saved.
    pub fn close_tab(&mut self, i: usize) {
        if self.tabs[i].doc.dirty() {
            self.go_tab(i);
            self.sheet = Some(Sheet::Unsaved(Then::Close));
            self.focus = Focus::Sheet;
            return;
        }
        self.drop_tab(i);
    }

    pub(crate) fn drop_tab(&mut self, i: usize) {
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.names = 1;
            self.tabs.push(Tab::new(Doc::default(), "Untitled.txt".into(), String::new()));
        }
        let last = self.tabs.len() - 1;
        let to = |k: usize| if k > i { k - 1 } else { k.min(last) };
        // (Both sides may show the same tab now.)
        (self.cur, self.other) = (to(self.cur), to(self.other));
        self.pin();
        self.go_tab(self.cur);
    }

    /// The window is being closed.
    pub fn close(&mut self) {
        match self.tabs.iter().position(|t| t.doc.dirty()) {
            None => self.quit = true,
            Some(i) => {
                self.go_tab(i);
                self.sheet = Some(Sheet::Unsaved(Then::Quit));
                self.focus = Focus::Sheet;
            }
        }
    }

    // ---- find and replace ----

    /// The pattern or a switch changed.
    pub(crate) fn new_pattern(&mut self) {
        self.bar.query.text = self.bar.find.to_string();
        self.bar.error.clear();
        self.bar.finder = None;
        if !self.bar.query.text.is_empty() {
            match Finder::new(&self.bar.query) {
                Ok(f) => self.bar.finder = Some(f),
                Err(e) => self.bar.error = e,
            }
        }
        self.bar.jump = (!self.panel.open).then_some(self.tabs[self.cur].doc.selected().start);
        self.new_template();
        self.search_again();
    }

    /// A pattern was picked in the help.
    pub(crate) fn use_sample(&mut self) {
        self.focus = Focus::Find;
        self.new_pattern();
    }

    fn new_template(&mut self) {
        self.bar.template = Template::new(&self.bar.with, self.bar.query.regex);
        if let Some(f) = &self.bar.finder {
            self.bar.error = self.bar.template.missing(f).map_or(String::new(), |g| format!("The pattern has no group {g}"));
        }
        self.dirty = true;
    }

    pub(crate) fn search_again(&mut self) {
        for t in &mut self.tabs {
            t.searched = u64::MAX;
        }
        self.dirty = true;
    }

    /// Look on for a few ms. True: there is more to do.
    fn search_on(&mut self, host: &mut dyn Host, now: u64) -> bool {
        let Some(f) = self.bar.finder.as_ref().filter(|_| self.bar.open && !self.panel.open) else { return false };
        let order = core::iter::once(self.cur).chain((0..self.tabs.len()).filter(|&i| i != self.cur && self.bar.all));
        let mut more = false;
        for i in order {
            let t = &mut self.tabs[i];
            if t.searched != t.doc.version() {
                // A large text isn't searched again between two letters typed.
                if t.search.is_some() && t.searched != u64::MAX && t.doc.len() > 2 << 20 && now < self.used + 400 {
                    more = true;
                    continue;
                }
                let range = self.bar.within.clone().filter(|_| i == self.cur).unwrap_or(0..t.doc.len());
                // (The same text as last time needn't be put together again.)
                let text = match t.search.take() {
                    Some(s) if t.searched == u64::MAX && s.text.len() == t.doc.len() && t.doc.text() == s.text.as_str() => s.text,
                    _ => t.doc.text().to_string(),
                };
                t.search = Some(Search::new(text, range));
                t.searched = t.doc.version();
            }
            let Some(s) = t.search.as_mut() else { continue };
            while !s.done && host.now() < now + 12 {
                s.step(f);
                self.dirty = true;
            }
            if !s.done {
                more = true;
                break;
            }
        }
        if let (Some(from), Some(s)) = (self.bar.jump, self.tabs[self.cur].found())
            && (s.done || s.hits.last().is_some_and(|h| h.0 as usize >= from))
        {
            self.bar.jump = None;
            let hit = s.after(from).map(|k| s.hits[k]);
            if let Some((a, b)) = hit {
                self.tab().doc.put(b as usize, a as usize);
                (self.show, self.dirty) = (true, true);
            }
        }
        more
    }

    /// Finish the search of tab `i` now.
    fn finish(&mut self, i: usize) {
        let Some(f) = &self.bar.finder else { return };
        let t = &mut self.tabs[i];
        if t.searched != t.doc.version() || t.search.is_none() {
            let range = self.bar.within.clone().filter(|_| i == self.cur).unwrap_or(0..t.doc.len());
            t.search = Some(Search::new(t.doc.text().to_string(), range));
            t.searched = t.doc.version();
        }
        if let Some(s) = &mut t.search {
            while !s.done {
                s.step(f);
            }
        }
    }

    pub fn find_next(&mut self, back: bool) {
        if !self.bar.open || self.bar.finder.is_none() {
            return self.open_find(self.bar.replace);
        }
        self.finish(self.cur);
        let sel = self.tabs[self.cur].doc.selected();
        let Some(s) = self.tabs[self.cur].found() else { return };
        // (A match of nothing, as of ^, isn't found again where it is.)
        let on = s.exactly(sel.clone()).is_some();
        let k = if back { s.before(sel.start) } else { s.after(if on && sel.is_empty() { sel.end + 1 } else if on { sel.end } else { sel.start }) };
        if let Some((a, b)) = k.map(|k| s.hits[k]) {
            self.tab().doc.put(b as usize, a as usize);
        }
        (self.bar.jump, self.show, self.dirty, self.handles, self.pill) = (None, true, true, false, false);
    }

    /// What is selected is what to look for.
    pub(crate) fn take_selected(&mut self) {
        let sel = self.tab().doc.selected();
        if !sel.is_empty() && sel.len() < 200 {
            let t = self.tab().doc.part(sel);
            if !t.contains('\n') && !((self.bar.open || self.panel.open) && self.bar.query.regex) {
                self.bar.find.set(&if self.bar.query.regex { fancy_regex::escape(&t).into_owned() } else { t });
            }
        }
    }

    fn open_find(&mut self, replace: bool) {
        self.take_selected();
        self.panel.open = false;
        self.bar.open = true;
        self.bar.replace = replace;
        self.focus = Focus::Find;
        self.bar.find.select_all();
        self.new_pattern();
        (self.handles, self.pill, self.show) = (false, false, true);
    }

    fn close_find(&mut self) {
        self.bar.open = false;
        self.bar.within = None;
        self.focus = Focus::Text;
        for t in &mut self.tabs {
            t.search = None;
        }
        (self.dirty, self.show) = (true, true);
    }

    fn replace_one(&mut self, host: &mut dyn Host) {
        if self.bar.finder.is_none() || !self.bar.error.is_empty() {
            return;
        }
        self.finish(self.cur);
        let sel = self.tabs[self.cur].doc.selected();
        let (Some(f), Some(s)) = (&self.bar.finder, self.tabs[self.cur].found()) else { return };
        if s.exactly(sel.clone()).is_none() {
            if s.hits.is_empty() {
                self.say(host, "Nothing to replace");
            }
            return self.find_next(false);
        }
        let new = f.replacement(&s.text, s.range.clone(), sel.clone(), &self.bar.template);
        let empty = sel.is_empty();
        if let Some(w) = &mut self.bar.within {
            w.end = w.end + new.len() - sel.len();
        }
        let t = self.tab();
        t.doc.replace(sel.clone(), &new);
        let after = sel.start + new.len();
        self.bar.jump = Some(if empty { after + 1 } else { after });
        self.finish(self.cur);
        self.dirty = true;
    }

    fn replace_all(&mut self, host: &mut dyn Host) {
        if self.bar.finder.is_none() || !self.bar.error.is_empty() {
            return;
        }
        let which: Vec<usize> = if self.bar.all { (0..self.tabs.len()).collect() } else { vec![self.cur] };
        self.groups += 1;
        let (mut n, mut files, mut stopped) = (0, 0, 0);
        for i in which {
            self.finish(i);
            let Some(f) = &self.bar.finder else { return };
            let t = &mut self.tabs[i];
            let Some(s) = t.search.take() else { continue };
            stopped += s.stopped;
            if s.hits.is_empty() {
                continue;
            }
            let new = f.replace(&s.text, s.range.clone(), &s.hits, &self.bar.template);
            n += s.hits.len();
            files += 1;
            if let Some(w) = self.bar.within.as_mut().filter(|_| i == self.cur) {
                w.end = w.end + new.len() - s.text.len();
            }
            t.doc.replace_all(&new, self.groups);
        }
        let mut t = match (n, files) {
            (0, _) => "Nothing to replace".to_string(),
            (_, 1) => format!("Replaced {}", count(n)),
            _ => format!("Replaced {} in {files} files", count(n)),
        };
        if stopped > 0 {
            t.push_str(&format!(". The pattern took too long on {stopped} lines, which stay as they were"));
        }
        self.say(host, t);
        (self.show, self.bar.jump) = (true, None);
        self.search_again();
    }

    /// Undo, or do again: a replace in several files goes back in all of them.
    fn undo(&mut self, host: &mut dyn Host, again: bool) {
        self.bar.within = None;
        // A replace in files on the drive goes back there too.
        let g = self.tab().doc.next_group(again);
        if self.undo_group(again, g) {
            return;
        }
        let g = self.tab().doc.undo(again);
        let mut n = 1;
        for i in 0..self.tabs.len() {
            if g != 0 && i != self.cur && self.tabs[i].doc.next_group(again) == g {
                self.tabs[i].doc.undo(again);
                n += 1;
            }
        }
        if n > 1 {
            self.say(host, format!("{} in {n} files", if again { "Replaced again" } else { "Undone" }));
        }
        self.changed();
    }

    // ---- commands and keys ----

    /// The text or its caret changed by a key or command.
    pub(crate) fn changed(&mut self) {
        (self.show, self.dirty, self.handles, self.pill) = (true, true, false, false);
        self.fling = None;
    }

    pub fn command(&mut self, host: &mut dyn Host, c: Cmd) {
        self.used = host.now();
        self.dirty = true;
        if self.sheet.is_some() && !matches!(c, Cmd::Cut | Cmd::Copy | Cmd::Paste | Cmd::SelectAll | Cmd::Undo | Cmd::Redo) {
            return;
        }
        if self.panel.open {
            match c {
                Cmd::Undo | Cmd::Redo => return self.undo_panel(c == Cmd::Redo),
                Cmd::CloseTab => return self.close_panel(),
                // These are about the text behind it.
                Cmd::FindNext | Cmd::FindPrevious | Cmd::GoTo | Cmd::WindowsEnds | Cmd::UnixEnds | Cmd::Utf8 | Cmd::Wrap | Cmd::Side => self.close_panel(),
                c if c as usize >= Cmd::Column as usize => self.close_panel(),
                _ => {}
            }
        }
        match c {
            Cmd::FindInFiles => self.open_panel(host),
            Cmd::New => self.blank(),
            Cmd::Open => self.open_files(host, false, Then::Nothing),
            Cmd::Save => {
                self.save(host, self.cur, Then::Nothing);
            }
            Cmd::SaveAs => self.open_files(host, true, Then::Nothing),
            Cmd::SaveAll => self.save_rest(host, Then::SaveAll),
            Cmd::CloseTab => self.close_tab(self.cur),
            Cmd::Undo => self.edit(host, Edit::Undo),
            Cmd::Redo => self.edit(host, Edit::Redo),
            Cmd::Cut => self.edit(host, Edit::Cut),
            Cmd::Copy => self.edit(host, Edit::Copy),
            Cmd::Paste => self.edit(host, Edit::Paste),
            Cmd::SelectAll => self.edit(host, Edit::SelectAll),
            Cmd::Find => self.open_find(false),
            Cmd::Replace => self.open_find(true),
            Cmd::FindNext => self.find_next(false),
            Cmd::FindPrevious => self.find_next(true),
            Cmd::GoTo => {
                self.sheet = Some(Sheet::GoTo(Field::new(9).allow(|_, c| c.is_ascii_digit().then_some(c))));
                self.focus = Focus::Sheet;
            }
            Cmd::Wrap => {
                self.wrap = !self.wrap;
                self.show = true;
                self.keep(host);
            }
            Cmd::Side => {
                self.side = !self.side;
                self.keep(host);
            }
            Cmd::ZoomIn => self.zoom(host, 2),
            Cmd::ZoomOut => self.zoom(host, -2),
            Cmd::ZoomNormal => self.zoom(host, SIZE - self.size),
            Cmd::WindowsEnds | Cmd::UnixEnds => {
                let to = if c == Cmd::WindowsEnds { Ends::Windows } else { Ends::Unix };
                let d = &mut self.tab().doc;
                if d.ends != to {
                    if d.ends == Ends::Mixed {
                        let t = d.text().to_string().replace("\r\n", "\n");
                        d.replace_all(&t, 0);
                    }
                    d.ends = to;
                    d.touched();
                }
            }
            Cmd::Utf8 => {
                let d = &mut self.tab().doc;
                if d.coding != Coding::Utf8 {
                    d.coding = Coding::Utf8;
                    d.touched();
                }
            }
            Cmd::Column => {
                self.column = !self.column;
                self.focus = Focus::Text;
                let d = &mut self.tab().doc;
                if d.block().is_some() {
                    d.put(d.at(), d.at());
                }
                if self.column {
                    self.say(host, "Column selection is on: drag, or hold Shift with the arrows");
                }
            }
            Cmd::Upper | Cmd::Lower | Cmd::Title => {
                let to = match c {
                    Cmd::Upper => Case::Upper,
                    Cmd::Lower => Case::Lower,
                    _ => Case::Title,
                };
                self.lines_command(|d| d.recase(to));
            }
            Cmd::SortUp | Cmd::SortDown => {
                let n = self.lines_command(|d| d.sort(c == Cmd::SortDown));
                self.say(host, n.map_or("The lines are in this order already".into(), |n| format!("Sorted {} lines", count(n.0))));
            }
            Cmd::Doubles => {
                let n = self.lines_command(Doc::remove_doubles).map(|n| n.0 - n.1);
                self.say(host, match n {
                    None => "No line is there twice".into(),
                    Some(1) => "Removed 1 line that was there already".into(),
                    Some(n) => format!("Removed {} lines that were there already", count(n)),
                });
            }
            Cmd::Mark => {
                let d = &mut self.tab().doc;
                d.toggle_mark(d.line_of(d.at()));
            }
            Cmd::NextMark | Cmd::PreviousMark => {
                self.focus = Focus::Text;
                if self.tab().doc.go_mark(c == Cmd::PreviousMark) {
                    self.changed();
                } else {
                    self.say(host, "There are no bookmarks: Ctrl+F2, or a tap left of a line's number, sets one");
                }
            }
            Cmd::ClearMarks => self.tab().doc.clear_marks(),
            Cmd::Bracket => {
                self.focus = Focus::Text;
                let t = &mut self.tabs[self.cur];
                let line = t.doc.line_of(t.doc.at());
                while !t.code.ready(&mut t.doc, line, usize::MAX) {}
                match t.code.pair(&t.doc, usize::MAX) {
                    Some((_, to)) => {
                        t.doc.put(to, to);
                        self.changed();
                    }
                    None => self.say(host, "No bracket at the caret that belongs to another"),
                }
            }
            Cmd::Split => self.set_split(!self.split),
            Cmd::OtherSide => {
                if self.split {
                    self.other_side();
                }
            }
            Cmd::PatternHelp => {
                self.sheet = Some(Sheet::Help);
                self.focus = Focus::Sheet;
            }
        }
    }

    /// A change of whole lines or words, wherever typing goes now.
    fn lines_command<T>(&mut self, f: impl FnOnce(&mut Doc) -> T) -> T {
        self.focus = Focus::Text;
        self.bar.within = None;
        let r = f(&mut self.tab().doc);
        self.changed();
        r
    }

    fn zoom(&mut self, host: &mut dyn Host, by: i32) {
        self.size = (self.size + by).clamp(12, 72);
        (self.dirty, self.show) = (true, true);
        self.keep(host);
    }

    /// The text box in use.
    fn field(&mut self) -> Option<&mut Field> {
        match self.focus {
            Focus::Text => None,
            Focus::Find => Some(&mut self.bar.find),
            Focus::With => Some(&mut self.bar.with),
            Focus::Types => Some(&mut self.panel.types),
            Focus::Results => None,
            Focus::Sheet => self.sheet.as_mut().and_then(|s| s.field()),
        }
    }

    /// After a text box was typed in.
    fn typed(&mut self) {
        self.dirty = true;
        match self.focus {
            Focus::Find if *self.bar.find != *self.bar.query.text => self.new_pattern(),
            Focus::With => self.new_template(),
            Focus::Sheet => self.sheet_typed(),
            _ => {}
        }
    }

    fn edit(&mut self, host: &mut dyn Host, e: Edit) {
        if self.focus != Focus::Text {
            if let Some(f) = self.field() {
                f.edit(e, &mut Board(host));
                self.typed();
            } else if self.focus == Focus::Results && matches!(e, Edit::Undo | Edit::Redo) {
                self.undo_panel(e == Edit::Redo);
            }
            return;
        }
        let d = &mut self.tabs[self.cur].doc;
        let v = d.version();
        match e {
            Edit::Go(to, true) if self.column || d.block().is_some() => d.block_go(to),
            Edit::Go(to, select) => d.go(to, select),
            Edit::Remove(to) => d.remove(to),
            Edit::SelectAll => {
                d.select_all();
                self.dirty = true;
                return;
            }
            Edit::Copy | Edit::Cut => {
                if !d.has_selected() {
                    return;
                }
                let t = d.selected_text();
                host.copy(&t);
                self.rows = if d.block().is_some() { t } else { String::new() };
                if e == Edit::Copy {
                    (self.pill, self.dirty) = (false, true);
                    return;
                }
                d.remove(To::Right);
            }
            Edit::Paste => {
                if let Some(t) = host.paste() {
                    if t.contains('\n') && t == self.rows { d.insert_block(&t) } else { d.insert_text(&t) }
                }
            }
            Edit::Undo | Edit::Redo => return self.undo(host, e == Edit::Redo),
        }
        if d.version() != v {
            self.bar.within = None;
        }
        self.changed();
    }

    /// A letter, or Enter, Escape, Backspace, Tab or an arrow.
    pub fn key(&mut self, host: &mut dyn Host, c: char) {
        self.used = host.now();
        self.dirty = true;
        match c {
            '\u{1b}' => {
                if self.sheet.is_some() {
                    self.act(host, Act::Cancel);
                } else if self.panel.busy() {
                    self.stop_panel(host);
                } else if self.panel.open {
                    self.close_panel();
                } else if self.bar.open {
                    self.close_find();
                } else {
                    self.column = false;
                    let at = self.tab().doc.at();
                    self.tab().doc.put(at, at);
                    self.changed();
                }
            }
            '\u{8}' => self.edit(host, Edit::Remove(To::Left)),
            '\u{2190}' => self.edit(host, Edit::Go(To::Left, false)),
            '\u{2192}' => self.edit(host, Edit::Go(To::Right, false)),
            '\u{2191}' | '\u{2193}' if self.focus == Focus::Sheet => self.sheet_arrow(if c == '\u{2193}' { 1 } else { -1 }),
            '\u{2191}' => self.rows(-1, false),
            '\u{2193}' => self.rows(1, false),
            '\r' | '\n' => match self.focus {
                Focus::Text => {
                    self.bar.within = None;
                    self.tab().doc.enter();
                    self.changed();
                }
                Focus::Results => self.open_hit(host),
                Focus::Find | Focus::With | Focus::Types if self.panel.open => self.look(host),
                Focus::Types => {}
                Focus::Find => self.find_next(false),
                Focus::With => self.replace_one(host),
                Focus::Sheet => self.act(host, Act::Yes),
            },
            '\t' => match self.focus {
                Focus::Text => {
                    self.bar.within = None;
                    self.tab().doc.tab(false);
                    self.changed();
                }
                _ if self.panel.open && self.sheet.is_none() => self.next_field(false),
                Focus::Find if self.bar.replace => {
                    self.focus = Focus::With;
                    self.bar.with.select_all();
                }
                Focus::With => {
                    self.focus = Focus::Find;
                    self.bar.find.select_all();
                }
                _ => {}
            },
            ' ' if self.focus == Focus::Results => self.tick_row(host),
            c if c.is_control() => {}
            c => {
                if self.focus == Focus::Text {
                    self.bar.within = None;
                    self.tab().doc.insert(c);
                    self.changed();
                } else if let Some(f) = self.field() {
                    f.insert(c);
                    self.typed();
                }
            }
        }
    }

    /// Tab, or Shift+Tab, in Find in Files.
    fn next_field(&mut self, back: bool) {
        let all = [Focus::Find, Focus::With, Focus::Types, Focus::Results];
        let i = all.iter().position(|f| *f == self.focus).unwrap_or(0);
        self.focus = all[(i + if back { 3 } else { 1 }) % 4];
        if let Some(f) = self.field() {
            f.select_all();
        }
    }

    fn rows(&mut self, n: isize, select: bool) {
        if self.panel.open && self.sheet.is_none() {
            self.focus = Focus::Results;
            return self.panel_rows(n);
        }
        if self.focus != Focus::Text {
            return;
        }
        let d = &mut self.tabs[self.cur].doc;
        if select && (self.column || d.block().is_some()) {
            d.block_lines(n);
            return self.changed();
        }
        let marks = self.bar.marks();
        self.tabs[self.cur].go_rows(n, select, &self.m, marks.as_ref());
        self.changed();
    }

    /// A key with Ctrl or Shift, or one without a letter (its USB code).
    pub fn edit_key(&mut self, host: &mut dyn Host, mods: u8, code: u8) {
        self.used = host.now();
        self.dirty = true;
        let (ctrl, shift) = (mods & CTRL != 0, mods & SHIFT != 0);
        let page = (self.m.text.h / self.m.row.max(1) - 1).max(1) as isize;
        if mods & ALT != 0 {
            // Alt+Shift+arrows: a block, as in Visual Studio.
            if self.focus == Focus::Text && !self.panel.open && shift {
                let d = &mut self.tab().doc;
                match code {
                    0x50 => d.block_go(To::Left),
                    0x4F => d.block_go(To::Right),
                    0x51 => d.block_lines(1),
                    0x52 => d.block_lines(-1),
                    _ => return,
                }
                self.changed();
            }
            return;
        }
        match (ctrl, shift, code) {
            (true, false, 0x18) => self.command(host, Cmd::Lower),
            (true, true, 0x18) => self.command(host, Cmd::Upper),
            (true, false, 0x3B) => self.command(host, Cmd::Mark),
            (false, _, 0x3B) => self.command(host, if shift { Cmd::PreviousMark } else { Cmd::NextMark }),
            (true, false, 0x10) => self.command(host, Cmd::Bracket),
            (false, false, 0x3F) => self.command(host, Cmd::OtherSide),
            (true, false, 0x09) => self.command(host, Cmd::Find),
            (true, true, 0x09) => self.command(host, Cmd::FindInFiles),
            (true, false, 0x0B) => self.command(host, Cmd::Replace),
            (true, false, 0x0A) => self.command(host, Cmd::GoTo),
            (false, _, 0x3C) => self.command(host, if shift { Cmd::FindPrevious } else { Cmd::FindNext }),
            (true, false, 0x11 | 0x17) => self.command(host, Cmd::New),
            (true, false, 0x12) => self.command(host, Cmd::Open),
            (true, false, 0x16) => self.command(host, Cmd::Save),
            (true, true, 0x16) => self.command(host, Cmd::SaveAs),
            (true, false, 0x1A | 0x3D) => self.command(host, Cmd::CloseTab),
            (true, false, 0x05) => self.command(host, Cmd::Side),
            (true, _, 0x2E) => self.zoom(host, 2),
            (true, _, 0x2D) => self.zoom(host, -2),
            (true, false, 0x27) => self.command(host, Cmd::ZoomNormal),
            (true, _, 0x2B) if self.sheet.is_none() => {
                let n = self.tabs.len();
                self.go_tab((self.cur + if shift { n - 1 } else { 1 }) % n);
            }
            (false, true, 0x2B) if self.focus == Focus::Text => {
                self.tab().doc.tab(true);
                self.changed();
            }
            (false, true, 0x2B) if self.panel.open && self.sheet.is_none() => self.next_field(true),
            (false, true, 0x2B) => self.key(host, '\t'),
            (false, true, 0x28) if self.focus == Focus::Find && !self.panel.open => self.find_next(true),
            (_, _, 0x28) => self.key(host, '\r'),
            (false, _, 0x51 | 0x52) => self.rows(if code == 0x51 { 1 } else { -1 }, shift),
            (true, _, 0x51 | 0x52) if self.focus == Focus::Text => {
                self.scroll(if code == 0x51 { self.m.row } else { -self.m.row });
            }
            (false, _, 0x4B | 0x4E) => self.rows(if code == 0x4E { page } else { -page }, shift),
            _ => {
                if let Some(e) = field::edit(mods, code) {
                    self.edit(host, e);
                }
            }
        }
    }

    fn scroll(&mut self, by: i32) -> bool {
        let marks = self.bar.marks();
        let moved = self.tabs[self.cur].scroll(by, &self.m, marks.as_ref());
        self.dirty |= moved;
        self.pill &= !moved;
        moved
    }

    /// Scroll what is under (x, y).
    fn scroll_at(&mut self, d: Drag, by: i32) -> bool {
        let clamp = |v: &mut i32, max: i32| {
            let to = (*v + by).clamp(0, max.max(0));
            let moved = to != *v;
            *v = to;
            moved
        };
        self.dirty = true;
        match d {
            Drag::Tabs => clamp(&mut self.tab_scroll, self.tab_max),
            Drag::List => match self.sheet.as_mut() {
                Some(Sheet::Files(f)) => clamp(&mut f.scroll, self.list_max),
                Some(_) => false,
                None if self.panel.open => clamp(&mut self.panel.scroll, self.panel.max),
                None => clamp(&mut self.side_scroll, self.side_max),
            },
            _ => self.scroll(by),
        }
    }

    pub fn wheel(&mut self, host: &mut dyn Host, x: i32, y: i32, steps: i32, ctrl: bool) {
        self.fling = None;
        if ctrl {
            return self.zoom(host, if steps > 0 { -2 } else { 2 });
        }
        // (The other side scrolls under the pointer without being typed in.)
        let other = self.sheet.is_none() && self.find_hit(x, y) == Act::Other;
        if other {
            self.flip();
        }
        let d = if self.sheet.is_some() { Drag::List } else { self.under(x, y) };
        self.scroll_at(d, steps * self.m.row);
        if other {
            self.flip();
        }
    }

    // ---- touch ----

    fn find_hit(&self, x: i32, y: i32) -> Act {
        // The last drawn is on top.
        self.hits.iter().rev().find(|(r, _)| r.has(x, y)).map_or(Act::Nothing, |h| h.1)
    }

    /// What a finger that moves here scrolls.
    fn under(&self, x: i32, y: i32) -> Drag {
        let l = self.layout();
        if self.sheet.is_some() || l.side.has(x, y) {
            Drag::List
        } else if l.tabs.has(x, y) {
            Drag::Tabs
        } else if self.panel.open {
            if l.text.has(x, y) { Drag::List } else { Drag::Done }
        } else if l.text.has(x, y) || l.gutter.has(x, y) {
            Drag::Scroll
        } else {
            Drag::Done
        }
    }

    /// A finger (or `mouse`, the pointer's button; `right` its right one). `keyboard`: a real
    /// one is in use, so none is needed on the screen.
    #[allow(clippy::too_many_arguments)]
    pub fn down(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32, mouse: bool, right: bool, keyboard: bool) {
        if self.press.is_some() {
            return; // (one finger at a time)
        }
        let now = host.now();
        self.used = now;
        self.dirty = true;
        let was_moving = self.fling.take().is_some();
        let mut act = self.find_hit(x, y);
        if act == Act::Other {
            self.other_side();
            self.draw(host);
            act = self.find_hit(x, y);
        }
        let near = (x - self.taps.1).abs() + (y - self.taps.2).abs() < self.s(40);
        let n = if now < self.taps.0 + 400 && near { self.taps.3 + 1 } else { 1 };
        self.taps = (now, x, y, n);
        let mut drag = if was_moving { Drag::Done } else { Drag::Tap };
        self.pill &= matches!(act, Act::Do(_) | Act::Handle(_));
        if keyboard {
            self.keys = false;
        }
        match act {
            Act::Text | Act::Gutter if right => {
                let at = self.point_at(x, y);
                if self.tab().doc.block().is_none() && !self.tab().doc.selected().contains(&at) {
                    self.tab().doc.put(at, at);
                }
                (self.focus, self.pill, drag) = (Focus::Text, true, Drag::Done);
            }
            Act::Text if mouse => {
                let at = self.point_at(x, y);
                self.focus = Focus::Text;
                self.handles = false;
                self.pick(at, n);
                self.corner = self.corner_at(x, y);
                drag = Drag::Select(n == 2);
            }
            Act::Handle(end) => drag = Drag::Handle(self.take_handle(end)),
            Act::Thumb => {
                drag = Drag::Thumb;
                self.thumb(y);
            }
            Act::FindField | Act::WithField | Act::TypesField | Act::SheetField => {
                self.focus = match act {
                    Act::FindField => Focus::Find,
                    Act::WithField => Focus::With,
                    Act::TypesField => Focus::Types,
                    _ => Focus::Sheet,
                };
                let at = self.field_at(act, x);
                if let Some(f) = self.field() {
                    if n == 2 { f.select_all() } else { f.put(at, at) }
                }
                self.keys = !keyboard;
                drag = Drag::Field;
            }
            Act::Key(k) => {
                self.press_key(host, k);
                drag = Drag::Done;
            }
            Act::Offer(k) => {
                self.pick_offer(host, k);
                drag = Drag::Done;
            }
            _ => {}
        }
        self.press = Some(Press { slot, act, drag, from: (x, y), last: (x, y), at: now, moved: now, speed: 0.0, again: now + HOLD_MS, lift: self.m.row });
    }

    fn point_at(&self, x: i32, y: i32) -> usize {
        let marks = self.bar.marks();
        self.tabs[self.cur].at_point(x, y, &self.m, marks.as_ref())
    }

    fn corner_at(&self, x: i32, y: i32) -> (usize, usize) {
        let marks = self.bar.marks();
        self.tabs[self.cur].corner_at(x, y, &self.m, marks.as_ref())
    }

    /// An end of what is selected is about to be dragged. Of a block that is always the
    /// caret's corner. Returns which end it is.
    fn take_handle(&mut self, end: bool) -> bool {
        let d = &mut self.tabs[self.cur].doc;
        let b = d.block().or_else(|| {
            let (sel, place) = (d.selected(), |at| (d.line_of(at), d.column(at)));
            self.column.then(|| Block { from: place(sel.start), at: place(sel.end) })
        });
        let Some(b) = b else { return end };
        self.corner = if end { b.from } else { b.at };
        d.set_block(Block { from: self.corner, at: if end { b.at } else { b.from } });
        true
    }

    /// Drag the block's other corner to (x, y).
    fn block_to(&mut self, x: i32, y: i32) {
        let at = self.corner_at(x, y);
        let from = self.corner;
        self.tab().doc.set_block(Block { from, at });
        self.dirty = true;
    }

    /// One tap puts the caret, two take the word, three the line.
    fn pick(&mut self, at: usize, n: u32) {
        let d = &mut self.tabs[self.cur].doc;
        match n {
            1 => d.put(at, at),
            2 => {
                let w = d.word(at);
                d.put(w.end, w.start);
            }
            _ => {
                let l = d.line_of(at);
                d.put(d.line_start(l + 1), d.line_start(l));
            }
        }
        self.bar.jump = None;
    }

    fn thumb(&mut self, y: i32) {
        if self.panel.open {
            return self.panel_thumb(y);
        }
        let l = self.layout();
        let t = self.tab();
        let part = (y - l.scroll.y).clamp(0, l.scroll.h) as u64;
        t.top = (part * t.doc.lines() as u64 / l.scroll.h.max(1) as u64) as usize;
        t.off = 0;
        self.scroll(0);
        self.dirty = true;
    }

    pub fn moved(&mut self, host: &mut dyn Host, slot: u32, x: i32, y: i32) {
        let slop = self.s(14);
        let Some(p) = self.press.as_mut().filter(|p| p.slot == slot) else { return };
        let now = host.now();
        let (from, last) = (p.from, p.last);
        if p.drag == Drag::Tap && (x - from.0).abs() + (y - from.1).abs() >= slop {
            let d = self.under(from.0, from.1);
            if let Some(p) = self.press.as_mut() {
                (p.drag, p.last) = (d, (x, y));
                self.dirty = true;
            }
            return;
        }
        let (dx, dy) = (x - last.0, y - last.1);
        let dt = (now - p.moved).max(1) as f32 / 1000.0;
        let by = if p.drag == Drag::Tabs { dx } else { dy };
        p.speed = p.speed * 0.6 - by as f32 / dt * 0.4;
        (p.last, p.moved) = ((x, y), now);
        let (drag, lift) = (p.drag, p.lift);
        match drag {
            Drag::Scroll | Drag::List | Drag::Tabs => {
                self.scroll_at(drag, -by);
                if drag == Drag::Scroll && dx != 0 {
                    let was = self.tab().left;
                    let m = self.m;
                    self.tab().slide(-dx, &m);
                    self.pill &= was == self.tab().left;
                }
            }
            Drag::Thumb => self.thumb(y),
            Drag::Select(words) => self.select_to(x, y, words),
            Drag::Handle(_) if self.tab().doc.block().is_some() => self.block_to(x, y - lift),
            Drag::Handle(end) => {
                let at = self.point_at(x, y - lift);
                let sel = self.tab().doc.selected();
                let fixed = if end { sel.start } else { sel.end };
                if at != fixed {
                    self.tab().doc.put(at, fixed);
                    if let Some(p) = self.press.as_mut() {
                        p.drag = Drag::Handle(at > fixed);
                    }
                }
                self.dirty = true;
            }
            Drag::Field => {
                let act = self.press.as_ref().map_or(Act::Nothing, |p| p.act);
                let at = self.field_at(act, x);
                if let Some(f) = self.field() {
                    let from = f.from();
                    f.put(at, from);
                }
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn select_to(&mut self, x: i32, y: i32, words: bool) {
        if self.column && !words {
            return self.block_to(x, y);
        }
        let mut at = self.point_at(x, y);
        let d = &mut self.tabs[self.cur].doc;
        let mut from = d.from();
        if words {
            let (w, s) = (d.word(at), d.selected());
            let start = d.word(from.min(s.end));
            (at, from) = if at < start.start { (w.start, start.end) } else { (w.end, start.start) };
        }
        d.put(at, from);
        self.dirty = true;
    }

    pub fn up(&mut self, host: &mut dyn Host, slot: u32, keyboard: bool) {
        let Some(p) = self.press.take_if(|p| p.slot == slot) else { return };
        let now = host.now();
        self.used = now;
        self.dirty = true;
        match p.drag {
            Drag::Tap if p.act == Act::Text => {
                let at = self.point_at(p.from.0, p.from.1);
                let sel = self.tab().doc.selected();
                self.focus = Focus::Text;
                if !keyboard {
                    self.keys = true;
                }
                if self.taps.3 == 1 && !sel.is_empty() && sel.contains(&at) && self.handles {
                    self.pill = true;
                    return;
                }
                // A tap where the caret is: Paste and the like.
                let again = self.taps.3 == 1 && sel == (at..at);
                self.pick(at, self.taps.3);
                self.handles = self.taps.3 > 1;
                self.pill = self.taps.3 > 1 || again;
            }
            Drag::Tap => {
                if self.find_hit(p.last.0, p.last.1) == p.act {
                    self.act(host, p.act);
                }
            }
            Drag::Scroll | Drag::List | Drag::Tabs if now - p.moved < 60 && p.speed.abs() > 150.0 => {
                self.fling = Some((p.drag, p.speed.clamp(-9000.0, 9000.0), now));
            }
            Drag::Handle(_) => self.pill = true,
            _ => {}
        }
    }

    /// The fingers turned out to be one of the desktop's own gestures.
    pub fn cancel(&mut self) {
        self.press = None;
        self.dirty = true;
    }

    pub(crate) fn pressed(&self, a: Act) -> bool {
        self.press.as_ref().is_some_and(|p| p.act == a)
    }

    fn press_key(&mut self, host: &mut dyn Host, k: Key) {
        if self.help(host, k) {
            self.shift &= matches!(k, Key::Back);
            return;
        }
        match k {
            Key::Char(c) => {
                self.key(host, c);
                self.shift = false;
            }
            Key::Shift => self.shift = !self.shift,
            Key::Page => self.page = (self.page + 1) % 3,
            Key::Back => self.key(host, '\u{8}'),
            Key::Enter => self.key(host, '\r'),
            Key::Tab => self.key(host, '\t'),
            Key::Left => self.edit(host, Edit::Go(To::Left, self.shift)),
            Key::Right => self.edit(host, Edit::Go(To::Right, self.shift)),
            Key::Up => self.rows(-1, self.shift),
            Key::Down => self.rows(1, self.shift),
            Key::Hide => self.keys = false,
        }
    }

    pub fn act(&mut self, host: &mut dyn Host, a: Act) {
        self.dirty = true;
        match a {
            Act::Do(c) => {
                self.command(host, c);
                if c == Cmd::SelectAll && self.focus == Focus::Text {
                    (self.pill, self.handles) = (true, true);
                }
            }
            Act::Tab(i) => self.go_tab(i),
            Act::CloseTab(i) => self.close_tab(i),
            Act::Gutter => {
                let marks = self.bar.marks();
                let line = self.tabs[self.cur].line_at(self.taps.2, &self.m, marks.as_ref());
                let d = &mut self.tab().doc;
                d.put(d.line_start(line + 1), d.line_start(line));
                self.focus = Focus::Text;
                self.handles = true;
            }
            Act::Mark => {
                let marks = self.bar.marks();
                let line = self.tabs[self.cur].line_at(self.taps.2, &self.m, marks.as_ref());
                self.tab().doc.toggle_mark(line);
            }
            Act::Case | Act::Word | Act::Regex => {
                let q = &mut self.bar.query;
                let v = match a {
                    Act::Case => &mut q.case,
                    Act::Word => &mut q.word,
                    _ => &mut q.regex,
                };
                *v = !*v;
                self.new_pattern();
                self.keep(host);
            }
            Act::CloseFind => self.close_find(),
            Act::More => {
                self.bar.replace = !self.bar.replace;
                if self.focus == Focus::With {
                    self.focus = Focus::Find;
                }
            }
            Act::Replace => self.replace_one(host),
            Act::ReplaceAll => self.replace_all(host),
            Act::Within => {
                let sel = self.tab().doc.selected();
                if self.bar.within.take().is_none() {
                    let whole = self.tab().found().is_some_and(|s| s.exactly(sel.clone()).is_some());
                    if sel.is_empty() || whole {
                        return self.say(host, "Select the text to search in first");
                    }
                    self.bar.all = false;
                    self.bar.within = Some(sel);
                }
                self.search_again();
            }
            Act::AllFiles => {
                self.bar.all = !self.bar.all;
                self.bar.within = None;
                self.search_again();
            }
            Act::Preview => {
                self.bar.preview = !self.bar.preview;
                self.keep(host);
            }
            Act::File(i) => {
                let Some(e) = self.folder.1.get(i).cloned() else { return };
                match e.kind {
                    Kind::Folder | Kind::Drive => self.list_side(host, e.to),
                    _ => {
                        self.open(host, &e.to, &e.name);
                    }
                }
            }
            a if self.panel_act(host, a) => {}
            a => self.sheet_act(host, a),
        }
    }

    fn list_side(&mut self, host: &mut dyn Host, to: String) {
        let mut rows = host.list(&to).unwrap_or_default();
        if let Some(up) = parent(&to) {
            rows.insert(0, Entry { kind: Kind::Folder, size: 0, date: String::new(), name: "..".into(), to: up });
        }
        self.folder = (to, rows);
        self.side_scroll = 0;
        self.dirty = true;
    }

    // ---- time ----

    /// How long nothing needs doing (ms).
    pub fn wait(&self, now: u64) -> u32 {
        if self.panel.busy() {
            return 0;
        }
        let searching = self.bar.open && !self.panel.open && self.bar.finder.is_some() && self.tabs.iter().enumerate().any(|(i, t)| (i == self.cur || self.bar.all) && !t.found().is_some_and(|s| s.done));
        if searching {
            return if now < self.used + 400 && self.tabs[self.cur].doc.len() > 2 << 20 { 30 } else { 0 };
        }
        if self.dirty {
            return 0;
        }
        if self.fling.is_some() {
            return 8;
        }
        if self.press.is_some() {
            return 25;
        }
        if now < self.used + 10_000 { 250 } else { 1000 }
    }

    /// Whatever goes on by itself; then the window is drawn, if it changed.
    pub fn tick(&mut self, host: &mut dyn Host) {
        let now = host.now();
        if let Some((d, v, t)) = self.fling {
            let dt = (now - t) as f32 / 1000.0;
            if dt > 0.0 {
                let on = self.scroll_at(d, (v * dt) as i32);
                let v = v * (1.0 - 2.2 * dt).max(0.0);
                self.fling = (on && v.abs() > 60.0).then_some((d, v, now));
            }
        }
        if let Some(p) = &self.press {
            let (act, drag, at, (x, y), again) = (p.act, p.drag, p.at, p.last, p.again);
            match act {
                // Held on the text: take the word, and more as the finger moves.
                Act::Text if drag == Drag::Tap && now >= at + HOLD_MS => {
                    let at = self.point_at(x, y);
                    self.focus = Focus::Text;
                    self.pick(at, 2);
                    self.handles = true;
                    self.take_handle(true);
                    if let Some(p) = &mut self.press {
                        (p.drag, p.lift) = (Drag::Handle(true), 0);
                    }
                    self.dirty = true;
                }
                Act::Key(k) if now >= again && !matches!(k, Key::Shift | Key::Page | Key::Hide | Key::Enter) => {
                    self.press_key(host, k);
                    if let Some(p) = &mut self.press {
                        p.again = now + 60;
                    }
                }
                _ => {}
            }
            // Selecting goes on past the window's edge.
            if matches!(drag, Drag::Select(_) | Drag::Handle(_)) {
                let t = self.m.text;
                let past = if y < t.y { y - t.y } else { (y - t.bottom()).max(0) };
                if past != 0 && self.scroll(past.clamp(-60, 60)) && let Drag::Select(w) = drag {
                    self.select_to(x, y.clamp(t.y, t.bottom() - 1), w);
                }
            }
        }
        if self.note.as_ref().is_some_and(|n| now >= n.1) {
            self.note = None;
            self.dirty = true;
        }
        // The caret stops blinking after a while: nothing is drawn then.
        let blink = now >= self.used + 10_000 || (now - self.used) / 500 % 2 == 0;
        if blink != self.blink {
            self.blink = blink;
            self.dirty |= self.sheet.is_none();
        }
        if self.side && self.layout().side.w > 0 && !self.tabs[self.cur].place.is_empty() && self.folder.0.is_empty() {
            let to = self.tabs[self.cur].place.clone();
            self.list_side(host, to);
        }
        self.search_on(host, now);
        self.panel_on(host, now);
        if self.keys {
            self.hear(host);
        }
        if self.dirty {
            self.draw(host);
        }
    }

    // ---- drawing ----

    pub(crate) fn layout(&self) -> Layout {
        let (w, h) = (self.w, self.h);
        let tools = rect(0, 0, w, self.s(58));
        let tabs = rect(0, tools.bottom(), w, self.s(50));
        let find = rect(0, tabs.bottom(), w, if self.panel.open { 240 } else if !self.bar.open { 0 } else { self.s(if self.bar.replace { 186 } else { 82 }) });
        let status = rect(0, h - self.s(44), w, self.s(44));
        let kh = if self.keys { self.s(430).min(h * 45 / 100) + self.offers_h() } else { 0 };
        let keys = rect(0, status.y - kh, w, kh);
        let body = keys.y - find.bottom();
        let sw = if self.side && !self.panel.open && w > self.s(1000) { self.s(330) } else { 0 };
        let side = rect(0, find.bottom(), sw, body);
        let size = self.s(self.size);
        let cell = self.mono.cell(size);
        let pane = |all: Rect, tab: usize, head: i32| {
            let digits = self.tabs.get(tab).map_or(1, |t| t.doc.lines().to_string().len()).max(3);
            let (y, h) = (all.y + head, (all.h - head).max(1));
            let gutter = rect(all.x, y, ((digits + 3) as f32 * cell) as i32, h);
            let scroll = rect(all.right() - self.s(26), y, self.s(26), h);
            Pane { all, gutter, text: rect(gutter.right(), y, (scroll.x - gutter.right()).max(1), h), scroll }
        };
        let room = rect(sw, side.y, w - sw, body);
        let panes = if self.split && !self.panel.open {
            let (gap, head) = (self.s(4).max(2), self.s(38));
            let half = (room.w - gap) / 2;
            let (left, right) = if self.right { (self.other, self.cur) } else { (self.cur, self.other) };
            [pane(rect(room.x, room.y, half, body), left, head), pane(rect(room.x + half + gap, room.y, room.w - half - gap, body), right, head)]
        } else {
            [pane(room, self.cur, 0); 2]
        };
        let Pane { gutter, text, scroll, .. } = panes[self.right as usize];
        if self.panel.open {
            let none = rect(0, side.y, 0, body);
            return Layout { tools, tabs, find, side, panes, gutter: none, text: rect(0, side.y, w, body), scroll: none, status, keys, size, cell };
        }
        Layout { tools, tabs, find, side, panes, gutter, text, scroll, status, keys, size, cell }
    }

    /// How letters are laid out on the left or `right` side.
    fn metrics(&self, l: &Layout, right: bool) -> Metrics {
        let p = l.panes[right as usize];
        let text = if self.panel.open { l.text } else { p.text };
        Metrics { text, gutter: p.gutter, size: l.size, row: l.size * 3 / 2, cell: l.cell, wrap: self.wrap.then_some(((text.w as f32 / l.cell) as usize).max(8)) }
    }

    /// Text in the middle of `r`, in letters of one width.
    fn mono_text(&mut self, c: &mut Canvas, x: i32, r: Rect, t: &str, inks: &[u32], size: i32) {
        let cell = self.mono.cell(size);
        for (i, ch) in t.chars().enumerate() {
            let ink = inks.get(i).copied().unwrap_or(TEXT);
            self.mono.put(c, x + (i as f32 * cell) as i32, r.y + (r.h + size * 7 / 10) / 2, ch, size, ink);
        }
    }

    /// The part of a text box in view, for a box `w` wide.
    fn field_window(&self, f: &Field, w: i32) -> Range<usize> {
        let cell = self.mono.cell(self.s(FIELD_SIZE));
        f.window((w as f32 / cell) as usize, |t| t.chars().count())
    }

    /// Where in the text box `act` the place x is.
    fn field_at(&mut self, act: Act, x: i32) -> usize {
        let Some(r) = self.hits.iter().rev().find(|h| h.1 == act).map(|h| h.0) else { return 0 };
        let inner = self.field_inner(r, act);
        let cell = self.mono.cell(self.s(FIELD_SIZE));
        let k = ((x - inner.x) as f32 / cell + 0.5).max(0.0) as usize;
        let Some(f) = (match act {
            Act::FindField => Some(&self.bar.find),
            Act::WithField => Some(&self.bar.with),
            Act::TypesField => Some(&self.panel.types),
            _ => self.sheet.as_ref().and_then(|s| s.field_ref()),
        }) else {
            return 0;
        };
        let v = self.field_window(f, inner.w);
        v.start + f[v].chars().take(k).map(char::len_utf8).sum::<usize>()
    }

    fn field_inner(&self, r: Rect, act: Act) -> Rect {
        let pad = self.s(16);
        rect(r.x + pad, r.y, r.w - 2 * pad - if act == Act::FindField { self.s(150) } else { 0 }, r.h)
    }

    pub(crate) fn draw_field(&mut self, c: &mut Canvas, r: Rect, act: Act, inks: Option<fn(&str) -> Vec<u32>>, on: bool) {
        c.ring(r, self.s(10), self.s(2).max(1), if on { ACCENT } else { EDGE }, FIELD);
        self.hits.push((r, act));
        let inner = self.field_inner(r, act);
        let f = match act {
            Act::FindField => self.bar.find.clone(),
            Act::WithField => self.bar.with.clone(),
            Act::TypesField => self.panel.types.clone(),
            _ => match self.sheet.as_ref().and_then(|s| s.field_ref()) {
                Some(f) => f.clone(),
                None => return,
            },
        };
        let size = self.s(FIELD_SIZE);
        let cell = self.mono.cell(size);
        let v = self.field_window(&f, inner.w);
        let x = |at: usize| inner.x + (f[v.start..at.clamp(v.start, v.end)].chars().count() as f32 * cell) as i32;
        let sel = f.selected();
        let tall = size * 3 / 2;
        let y = r.y + (r.h - tall) / 2;
        if on && !sel.is_empty() {
            c.fill(rect(x(sel.start), y, x(sel.end) - x(sel.start), tall), 0x1F4F86);
        }
        let inks: Vec<u32> = inks.map_or(vec![], |i| i(&f).into_iter().skip(f[..v.start].chars().count()).collect());
        self.mono_text(c, inner.x, r, &f[v.clone()], &inks, size);
        if on && self.blink {
            c.fill(rect(x(f.at()), y, self.s(3).max(2), tall), ACCENT);
        }
        // (Not a pattern, file types or a line's number.)
        let words = match act {
            Act::FindField | Act::WithField => !self.bar.query.regex,
            Act::TypesField => false,
            _ => matches!(self.sheet, Some(Sheet::Files(_))),
        };
        if on && words {
            self.spot = f.spot((x(f.at()), y, tall), true, false);
        }
    }

    pub(crate) fn button(&mut self, c: &mut Canvas, r: Rect, t: &str, act: Act, paper: u32, ink: u32) {
        let down = self.press.as_ref().is_some_and(|p| p.act == act && p.drag == Drag::Tap);
        c.round(r, self.s(12), if down { crate::canvas::mix(paper, WHITE, 40) } else { paper });
        c.centred(r.inset(self.s(6)), t, self.s(21), true, ink);
        self.hits.push((r, act));
    }

    fn icon_button(&mut self, c: &mut Canvas, r: Rect, i: Icon, act: Act, on: bool, usable: bool) {
        let down = self.press.as_ref().is_some_and(|p| p.act == act && p.drag == Drag::Tap);
        if on || down {
            c.round(r, self.s(12), if on { ACCENT } else { BUTTON });
        }
        c.icon(r, i, self.s(26), if on { WHITE } else if usable { TEXT } else { 0x4A505E });
        self.hits.push((r, act));
    }

    pub(crate) fn check(&mut self, c: &mut Canvas, x: i32, y: i32, t: &str, act: Act, on: bool) -> i32 {
        let b = self.s(26);
        let r = rect(x, y, b, b);
        if on {
            c.round(r, self.s(6), ACCENT);
            c.icon(r, Icon::Check, self.s(20), WHITE);
        } else {
            c.ring(r, self.s(6), self.s(2).max(1), 0x555C6B, CARD);
        }
        let size = self.s(19);
        let end = c.text(x + b + self.s(10), y + (b - size * 6 / 5) / 2, t, size, false, TEXT);
        let pad = self.s(8);
        self.hits.push((rect(x - pad, y - pad, end - x + 2 * pad, b + 2 * pad), act));
        end + self.s(34)
    }

    pub fn draw(&mut self, host: &mut dyn Host) {
        self.dirty = false;
        self.spot.clear();
        let (w, h) = (self.w, self.h);
        let l = self.layout();
        self.m = self.metrics(&l, self.right);
        if core::mem::take(&mut self.show) {
            let marks = self.bar.marks();
            self.tabs[self.cur].show_caret(&self.m, marks.as_ref());
        }
        self.hits.clear();
        let mut fonts = core::mem::take(&mut self.fonts);
        let px = host.px();
        let all = rect(0, 0, w, h);
        let mut c = Canvas { px, w, h, clip: all, fonts: &mut fonts };
        if self.panel.open {
            self.draw_panel(&mut c, l.find, l.text, l.status);
        } else {
            if self.split {
                self.draw_other(&mut c, &l);
            }
            self.draw_text(&mut c, &l);
            self.draw_side(&mut c, &l);
            self.draw_status(&mut c, &l);
            if self.bar.open {
                self.draw_find(&mut c, l.find);
            }
        }
        self.draw_tools(&mut c, l.tools);
        self.draw_tabs(&mut c, l.tabs);
        if self.keys {
            let bar = self.offers_h();
            self.draw_keys(&mut c, rect(l.keys.x, l.keys.y + bar, l.keys.w, l.keys.h - bar));
            if bar > 0 {
                self.draw_offers(&mut c, rect(l.keys.x, l.keys.y, l.keys.w, bar));
            }
        }
        if self.sheet.is_some() {
            // (Nothing behind it can be tapped; the keys can.)
            self.hits.retain(|h| matches!(h.1, Act::Key(_)));
            self.draw_sheet(&mut c, rect(0, 0, w, if self.keys { l.keys.y } else { h }));
        }
        if let Some((t, _)) = self.note.clone() {
            let size = self.s(20);
            let tw = c.fonts.width(&t, size, true).min(w - self.s(80));
            let r = rect((w - tw) / 2 - self.s(22), l.keys.y - self.s(74), tw + self.s(44), self.s(52));
            c.round(r, self.s(26), 0x39404F);
            c.centred(r.inset(self.s(14)), &t, size, true, WHITE);
        }
        self.fonts = fonts;
        // Only what changed goes to the screen.
        let px = host.px();
        let n = (w * h) as usize;
        let stale = core::mem::take(&mut self.fresh) || self.shown.len() != n;
        if stale {
            self.shown = px[..n].to_vec();
            return host.present(all);
        }
        let (mut y0, mut y1, mut x0, mut x1) = (h, 0, w, 0);
        for (y, (now, was)) in px[..n].chunks_exact(w as usize).zip(self.shown.chunks_exact_mut(w as usize)).enumerate() {
            if now != was {
                let first = now.iter().zip(was.iter()).position(|(a, b)| a != b).unwrap_or(0) as i32;
                let last = now.iter().zip(was.iter()).rposition(|(a, b)| a != b).unwrap_or(0) as i32;
                was.copy_from_slice(now);
                (y0, y1, x0, x1) = (y0.min(y as i32), y as i32 + 1, x0.min(first), x1.max(last + 1));
            }
        }
        if y1 > y0 {
            host.present(rect(x0, y0, x1 - x0, y1 - y0));
        }
    }

    /// Know the colours as far as the last line in view, or be back for more.
    fn colour(&mut self, m: &Metrics) {
        let t = &mut self.tabs[self.cur];
        if !t.code.ready(&mut t.doc, t.top + (m.text.h / m.row.max(1)) as usize + 1, 300_000) {
            self.dirty = true;
        }
    }

    /// The name over a side of Split View.
    fn draw_head(&mut self, c: &mut Canvas, r: Rect, front: bool) {
        let head = rect(r.x, r.y, r.w, self.s(38));
        c.fill(head, PANEL);
        c.fill(rect(r.x, head.bottom() - self.s(2).max(1), r.w, self.s(2).max(1)), if front { ACCENT } else { EDGE });
        let t = &self.tabs[self.cur];
        let mut x = r.x + self.s(16);
        if t.doc.dirty() {
            let d = self.s(9);
            c.round(rect(x, r.y + (head.h - d) / 2, d, d), d / 2, UNSAVED);
            x += d + self.s(10);
        }
        c.line(rect(x, r.y, r.right() - x - self.s(16), head.h), &t.name, self.s(18), front, if front { WHITE } else { DIM });
    }

    /// The side of Split View that isn't typed in.
    fn draw_other(&mut self, c: &mut Canvas, l: &Layout) {
        let (mine, theirs) = (l.panes[self.right as usize].all, l.panes[!self.right as usize]);
        let gap = rect(mine.right().min(theirs.all.right()), mine.y, (mine.x.max(theirs.all.x) - mine.right().min(theirs.all.right())).max(0), mine.h);
        c.fill(gap, EDGE);
        self.flip();
        let m = self.m;
        self.colour(&m);
        let marks = self.bar.marks().filter(|_| self.cur == self.other || self.bar.all);
        let t = &self.tabs[self.cur];
        t.draw(c, &mut self.mono, &m, marks.as_ref(), Look::default());
        self.draw_bar(c, theirs.scroll, false);
        self.draw_head(c, theirs.all, false);
        self.flip();
        self.hits.push((theirs.all, Act::Other));
    }

    /// The scroll bar in `r`. False: there is nothing to scroll.
    fn draw_bar(&mut self, c: &mut Canvas, r: Rect, held: bool) -> bool {
        c.fill(r, BG);
        let t = &self.tabs[self.cur];
        let lines = t.doc.lines() as i64;
        let seen = (r.h / self.m.row.max(1)) as i64;
        if lines <= seen {
            return false;
        }
        let track = r.h as i64;
        // Bookmarks, where they are in the file.
        for m in t.doc.marks() {
            c.fill(rect(r.x + self.s(4), r.y + (track * *m as i64 / lines) as i32, r.w - self.s(8), self.s(3).max(2)), ACCENT);
        }
        let th = (track * seen / lines).max(self.s(48) as i64);
        let y = (track - th) * t.top as i64 / (lines - seen).max(1);
        let tw = self.s(if held { 14 } else { 8 });
        c.round(rect(r.right() - tw - self.s(5), r.y + y.min(track - th) as i32, tw, th as i32), tw / 2, if held { 0x7C8494 } else { 0x434A58 });
        true
    }

    fn draw_text(&mut self, c: &mut Canvas, l: &Layout) {
        let m = self.m;
        self.colour(&m);
        let typing = self.focus == Focus::Text && self.tabs[self.cur].doc.selected().is_empty();
        let marks = self.bar.marks();
        let t = &self.tabs[self.cur];
        let pair = if typing && t.doc.block().is_none() { t.code.pair(&t.doc, 50_000) } else { None };
        t.draw(c, &mut self.mono, &m, marks.as_ref(), Look { caret: typing && self.blink, front: true, pair });
        if let (true, Some((x, y))) = (self.writes() && !self.keys, t.point(t.doc.at(), &m, marks.as_ref())) {
            let (before, after) = self.around();
            self.spot = spot_line((x, y, m.row), false, true, &before, after);
        }
        self.hits.push((l.gutter, Act::Gutter));
        self.hits.push((rect(l.gutter.x, l.gutter.y, l.gutter.w / 2, l.gutter.h), Act::Mark));
        self.hits.push((l.text, Act::Text));
        let held = self.press.as_ref().is_some_and(|p| p.drag == Drag::Thumb);
        if self.draw_bar(c, l.scroll, held) {
            self.hits.push((l.scroll, Act::Thumb));
        }
        if self.split {
            self.draw_head(c, l.panes[self.right as usize].all, true);
        }
        if self.sheet.is_some() || self.focus != Focus::Text || !(self.handles || self.pill) {
            return;
        }
        let marks = self.bar.marks();
        let t = &self.tabs[self.cur];
        let sel = t.doc.selected();
        let some = t.doc.has_selected();
        let ends = match t.doc.block() {
            Some(b) => [b.from, b.at].map(|p| t.corner(p, &m, marks.as_ref())),
            None => [sel.start, sel.end].map(|p| t.point(p, &m, marks.as_ref())),
        };
        let row = self.m.row;
        if self.handles && some {
            for (i, p) in ends.iter().enumerate() {
                let Some((x, y)) = *p else { continue };
                if y < l.text.y || y + row > l.text.bottom() || x < l.text.x || x > l.text.right() {
                    continue;
                }
                let d = self.s(26);
                c.fill(rect(x - 1, y, self.s(3), row), ACCENT);
                c.round(rect(x - d / 2, y + row, d, d), d / 2, ACCENT);
                let reach = self.s(34);
                self.hits.push((rect(x - reach, y + row - self.s(10), 2 * reach, 2 * reach), Act::Handle(i == 1)));
            }
        }
        if self.pill {
            let mut items = vec![];
            if some {
                items.extend([("Cut", Cmd::Cut), ("Copy", Cmd::Copy)]);
            }
            items.push(("Paste", Cmd::Paste));
            items.push(("Select All", Cmd::SelectAll));
            let (size, pad, h) = (self.s(20), self.s(20), self.s(54));
            let widths: Vec<i32> = items.iter().map(|i| c.fonts.width(i.0, size, true) + 2 * pad).collect();
            let w: i32 = widths.iter().sum();
            let (x, y) = ends[0].or(ends[1]).unwrap_or((l.text.x + l.text.w / 2, l.text.y + l.text.h / 2));
            let y = if y - h - self.s(12) >= l.text.y { y - h - self.s(12) } else { (y + row + self.s(44)).min(l.text.bottom() - h) };
            let mut x = (x - w / 2).clamp(l.text.x, (l.text.right() - w).max(l.text.x));
            c.round(rect(x, y, w, h), self.s(14), 0x39404F);
            for (i, (t, cmd)) in items.into_iter().enumerate() {
                let r = rect(x, y, widths[i], h);
                if i > 0 {
                    c.fill(rect(x, y + h / 4, 1, h / 2), 0x5A6272);
                }
                c.centred(r, t, size, true, WHITE);
                self.hits.push((r, Act::Do(cmd)));
                x += widths[i];
            }
        }
    }

    /// The toolbar: what is used most, from the left, in groups.
    fn draw_tools(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, BAR);
        let line = self.s(1).max(1);
        c.fill(rect(r.x, r.bottom() - line, r.w, line), EDGE);
        let (b, g) = (self.s(46), self.s(8));
        let d = &self.tabs[self.cur].doc;
        let dirty = d.dirty();
        let (undo, redo) = if self.panel.open { (self.panel.can_undo(false), self.panel.can_undo(true)) } else { (d.can_undo(), d.can_redo()) };
        let groups: [&[(Icon, Cmd, bool, bool)]; 4] = [
            &[(Icon::Page, Cmd::New, false, true), (Icon::Folder, Cmd::Open, false, true), (Icon::Save, Cmd::Save, false, dirty)],
            &[(Icon::Undo, Cmd::Undo, false, undo), (Icon::Redo, Cmd::Redo, false, redo)],
            &[(Icon::Find, Cmd::Find, self.bar.open && !self.panel.open, true), (Icon::FindFiles, Cmd::FindInFiles, self.panel.open, true)],
            &[(Icon::Side, Cmd::Side, self.side && !self.panel.open, true), (Icon::Split, Cmd::Split, self.split && !self.panel.open, true)],
        ];
        let y = r.y + (r.h - line - b) / 2;
        let mut x = r.x + g;
        for (k, group) in groups.into_iter().enumerate() {
            if k > 0 {
                c.fill(rect(x + g / 2, y + b / 5, line, b * 3 / 5), 0x434A58);
                x += g + g / 2;
            }
            for &(i, cmd, on, usable) in group {
                let act = match cmd {
                    Cmd::Find if on => Act::CloseFind,
                    Cmd::FindInFiles if on => Act::ClosePanel,
                    _ => Act::Do(cmd),
                };
                self.icon_button(c, rect(x, y, b, b), i, act, on, usable);
                x += b + g / 2;
            }
        }
    }

    fn draw_tabs(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, BAR);
        let (b, g) = (self.s(46), self.s(8));
        let y = r.y + (r.h - b) / 2;
        let room = r;
        let was = c.clip;
        c.clip = room;
        let size = self.s(20);
        let mut tx = room.x + g;
        for i in 0..self.tabs.len() {
            let name = c.fonts.fit(&self.tabs[i].name, size, false, self.s(280));
            let tw = self.s(16) + c.fonts.width(&name, size, false) + self.s(14) + self.s(44);
            // The one in front stays in view.
            if i == self.cur && self.press.is_none() && self.fling.is_none() {
                self.tab_scroll = self.tab_scroll.min(tx - g).max(tx + tw + b + g - room.right());
            }
            tx += tw + self.s(6);
        }
        self.tab_max = (tx + b + g - room.right()).max(0);
        self.tab_scroll = self.tab_scroll.clamp(0, self.tab_max);
        let mut x = room.x + g - self.tab_scroll;
        for i in 0..self.tabs.len() {
            let name = c.fonts.fit(&self.tabs[i].name, size, false, self.s(280));
            let nw = c.fonts.width(&name, size, false);
            let tw = self.s(16) + nw + self.s(14) + self.s(44);
            let t = rect(x, r.y + self.s(6), tw, r.h - self.s(6));
            let front = i == self.cur && !self.panel.open;
            if front {
                c.round(rect(t.x, t.y, t.w, t.h + self.s(12)), self.s(12), if self.bar.open { CARD } else { BG });
            }
            c.line(rect(t.x + self.s(16), t.y, nw + 2, t.h), &name, size, false, if front { WHITE } else { DIM });
            let k = rect(t.right() - self.s(48), t.y, self.s(48), t.h);
            self.hits.push((t.and(room), Act::Tab(i)));
            self.hits.push((k.and(room), Act::CloseTab(i)));
            if self.tabs[i].doc.dirty() {
                let d = self.s(11);
                c.round(rect(k.x + (k.w - d) / 2, k.y + (k.h - d) / 2, d, d), d / 2, UNSAVED);
            } else {
                c.icon(k, Icon::Close, self.s(20), DIM);
            }
            x += tw + self.s(6);
        }
        let plus = rect(x, y, b, b);
        c.icon(plus, Icon::Plus, self.s(24), TEXT);
        self.hits.push((plus.and(room), Act::Do(Cmd::New)));
        c.clip = was;
    }

    /// "2 of 13", or what is wrong.
    fn tally(&self) -> String {
        if self.bar.finder.is_none() {
            return String::new();
        }
        let t = &self.tabs[self.cur];
        let Some(s) = t.found() else { return "Searching...".into() };
        if !s.done {
            return format!("{}...", count(s.hits.len()));
        }
        match (s.hits.len(), s.exactly(t.doc.selected())) {
            (0, _) => "No matches".into(),
            (n, Some(k)) => format!("{} of {}", count(k + 1), count(n)),
            (1, None) => "1 match".into(),
            (n, None) => format!("{} matches", count(n)),
        }
    }

    fn draw_find(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, CARD);
        self.hits.push((r, Act::Nothing));
        let (pad, h, g) = (self.s(16), self.s(50), self.s(12));
        let size = self.s(20);
        let y = r.y + self.s(16);
        let more = rect(r.x + self.s(4), y, self.s(122), h);
        c.icon(rect(more.x, y, self.s(36), h), if self.bar.replace { Icon::Hide } else { Icon::Forward }, self.s(18), DIM);
        c.line(rect(more.x + self.s(38), y, more.w, h), "Find", size, false, 0xB9BECA);
        self.hits.push((more, Act::More));
        let left = r.x + self.s(136);
        // From the right: close, down, up, the count.
        let mut x = r.right() - pad - h;
        for (i, a) in [(Icon::Close, Act::CloseFind), (Icon::Hide, Act::Do(Cmd::FindNext)), (Icon::Up, Act::Do(Cmd::FindPrevious))] {
            self.icon_button(c, rect(x, y, h, h), i, a, false, true);
            x -= h + self.s(8);
        }
        let tw = self.s(200);
        x = x + h + self.s(8) - tw;
        let tally = self.tally();
        c.centred(rect(x, y, tw, h), &tally, size, false, if tally == "No matches" { 0xFF9A9E } else { DIM });
        self.draw_find_field(c, rect(left, y, x - left, h));
        if !self.bar.replace {
            return;
        }
        let y = y + h + self.s(14);
        c.line(rect(r.x + self.s(42), y, self.s(90), h), "Replace", size, false, 0xB9BECA);
        let n: usize = self.tabs.iter().enumerate().filter(|(i, _)| *i == self.cur || self.bar.all).filter_map(|(_, t)| t.found()).map(|s| s.hits.len()).sum();
        let label = if n == 0 { "Replace all".into() } else { format!("Replace all {}", count(n)) };
        let aw = c.fonts.width(&label, self.s(21), true) + self.s(48);
        let ok = n > 0 && self.bar.error.is_empty();
        let all = rect(r.right() - pad - aw, y, aw, h);
        self.button(c, all, &label, Act::ReplaceAll, if ok { ACCENT } else { BUTTON }, if ok { WHITE } else { DIM });
        let one = rect(all.x - g - self.s(132), y, self.s(132), h);
        self.button(c, one, "Replace", Act::Replace, BUTTON, if ok { WHITE } else { DIM });
        self.draw_with_field(c, rect(left, y, one.x - g - left, h));
        let y = y + h + self.s(14);
        let mut x = left;
        for (t, a, on) in [
            ("Selected text only", Act::Within, self.bar.within.is_some()),
            ("All open files", Act::AllFiles, self.bar.all),
            ("Show the result before replacing", Act::Preview, self.bar.preview),
        ] {
            x = self.check(c, x, y, t, a, on);
        }
        let hw = c.fonts.width("Pattern help", self.s(19), false);
        let help = rect(r.right() - pad - hw, y, hw, self.s(26));
        c.line(help, "Pattern help", self.s(19), false, DIM);
        self.hits.push((help.inset(-self.s(8)), Act::Do(Cmd::PatternHelp)));
        if !self.bar.error.is_empty() {
            c.line(rect(x, y, help.x - x - g, self.s(26)), &self.bar.error.clone(), self.s(19), false, 0xFF9A9E);
        }
    }

    /// The pattern, with its three switches.
    pub(crate) fn draw_find_field(&mut self, c: &mut Canvas, find: Rect) {
        let (y, h) = (find.y, find.h);
        let colours = self.bar.query.regex;
        self.draw_field(c, find, Act::FindField, colours.then_some(pattern_inks as fn(&str) -> Vec<u32>), self.focus == Focus::Find);
        let mut sx = find.right() - self.s(8);
        for (t, a, on) in [(".*", Act::Regex, self.bar.query.regex), ("ab", Act::Word, self.bar.query.word), ("Aa", Act::Case, self.bar.query.case)] {
            let b = rect(sx - self.s(44), y + self.s(6), self.s(44), h - self.s(12));
            if on {
                c.round(b, self.s(8), ACCENT);
            }
            c.centred(b, t, self.s(19), true, if on { WHITE } else { 0xB9BECA });
            if a == Act::Word {
                c.fill(rect(b.x + self.s(11), b.bottom() - self.s(8), b.w - self.s(22), self.s(2).max(1)), if on { WHITE } else { 0xB9BECA });
            }
            self.hits.push((b, a));
            sx = b.x - self.s(4);
        }
    }

    pub(crate) fn draw_with_field(&mut self, c: &mut Canvas, r: Rect) {
        self.draw_field(c, r, Act::WithField, self.bar.query.regex.then_some(template_inks as fn(&str) -> Vec<u32>), self.focus == Focus::With);
    }

    fn draw_side(&mut self, c: &mut Canvas, l: &Layout) {
        let r = l.side;
        if r.w == 0 {
            return;
        }
        let was = c.clip;
        c.clip = r;
        c.fill(r, PANEL);
        self.hits.push((r, Act::Nothing));
        let (row, pad) = (self.s(46), self.s(12));
        let mut y = r.y + self.s(10) - self.side_scroll;
        let head = |c: &mut Canvas, t: &str, y: i32, s: i32| c.line(rect(r.x + pad * 2 - pad / 6, y, r.w - 2 * pad, row - pad / 2), t, s, true, DIM);
        head(c, "OPEN FILES", y, self.s(17));
        y += row - pad / 2;
        let line = |a: &mut App, c: &mut Canvas, y: i32, icon: Icon, name: &str, act: Act, on: bool, dot: bool| {
            let b = rect(r.x + pad, y, r.w - 2 * pad, row);
            if on {
                c.round(b, a.s(10), ROW);
            }
            c.icon(rect(b.x + a.s(8), y, a.s(30), row), icon, a.s(24), if on { WHITE } else { 0x8AB4F0 });
            c.line(rect(b.x + a.s(45), y, b.w - a.s(45) - a.s(if dot { 34 } else { 10 }), row), name, a.s(20), false, if on { WHITE } else { TEXT });
            if dot {
                let d = a.s(11);
                c.round(rect(b.right() - a.s(24), y + (row - d) / 2, d, d), d / 2, UNSAVED);
            }
            a.hits.push((b.and(r), act));
        };
        for i in 0..self.tabs.len() {
            let (name, dot) = (self.tabs[i].name.clone(), self.tabs[i].doc.dirty());
            line(self, c, y, Icon::Page, &name, Act::Tab(i), i == self.cur, dot);
            y += row;
        }
        if !self.folder.1.is_empty() {
            y += pad;
            let title = format!("FOLDER: {}", self.folder.0.rsplit(['|', '/']).next().filter(|n| !n.is_empty()).unwrap_or("TOP").to_uppercase());
            head(c, &title, y, self.s(17));
            y += row - pad / 2;
            let rows = core::mem::take(&mut self.folder.1);
            for (i, e) in rows.iter().enumerate() {
                if y + row > r.y && y < r.bottom() {
                    line(self, c, y, if e.kind == Kind::Folder { Icon::Folder } else { Icon::Page }, &e.name, Act::File(i), false, false);
                }
                y += row;
            }
            self.folder.1 = rows;
        }
        self.side_max = (y + self.side_scroll + pad - r.bottom()).max(0);
        self.side_scroll = self.side_scroll.min(self.side_max);
        c.clip = was;
    }

    fn draw_status(&mut self, c: &mut Canvas, l: &Layout) {
        let r = l.status;
        c.fill(r, BAR);
        self.hits.push((r, Act::Nothing));
        let t = &self.tabs[self.cur];
        let d = &t.doc;
        let line = d.line_of(d.at());
        let lines = d.lines();
        let mut parts = vec![format!("Line {}, column {}", count(line + 1), count(d.column(d.at()) + 1)), format!("{} line{}", count(lines), if lines == 1 { "" } else { "s" })];
        let sel = d.selected();
        if let Some(b) = d.block() {
            let (lines, cols) = (b.lines(), b.columns().len());
            parts.push(format!("{} lines, {cols} column{} selected", count(lines.1 - lines.0 + 1), if cols == 1 { "" } else { "s" }));
        }
        if !sel.is_empty() {
            let n = if sel.len() > 4 << 20 { sel.len() } else { d.text().byte_slice(sel).chars().count() };
            parts.push(format!("{} selected", count(n)));
        }
        parts.push(t.code.lang.name.into());
        parts.push(d.coding.name().into());
        parts.push(d.ends.name().into());
        let mut x = r.x + self.s(22);
        for p in parts {
            x = c.text(x, r.y + (r.h - self.s(19) * 6 / 5) / 2, &p, self.s(19), false, 0xA9AFBD) + self.s(30);
        }
        if self.column {
            // (A tap turns it off again.)
            let (t, size) = ("Column selection", self.s(18));
            let b = rect(x, r.y + self.s(6), c.fonts.width(t, size, true) + self.s(60), r.h - self.s(12));
            c.round(b, b.h / 2, ACCENT);
            c.line(rect(b.x + self.s(16), b.y, b.w, b.h), t, size, true, WHITE);
            c.icon(rect(b.right() - self.s(38), b.y, self.s(32), b.h), Icon::Close, self.s(16), WHITE);
            self.hits.push((rect(b.x, r.y, b.w, r.h), Act::Do(Cmd::Column)));
        }
    }

    fn draw_keys(&mut self, c: &mut Canvas, r: Rect) {
        c.fill(r, PANEL);
        self.hits.push((r, Act::Nothing));
        let g = self.s(8);
        for (b, k, cap) in keys::keys(r, self.page, self.shift, g) {
            let act = Act::Key(k);
            let plain = matches!(k, Key::Char(_));
            let on = self.press.as_ref().is_some_and(|p| p.act == act) || k == Key::Shift && self.shift || k == Key::Enter;
            let paper = if on { ACCENT } else if plain { 0x3A404F } else { 0x272C38 };
            c.round(b, self.s(10), paper);
            match cap {
                Cap::Letter(ch) => c.centred(b, ch.encode_utf8(&mut [0; 4]), self.s(25), false, WHITE),
                Cap::Word(t) => c.centred(b, t, self.s(21), false, 0xB9BECA),
                Cap::Icon(i) => c.icon(b, i, self.s(26), WHITE),
            }
            // No gaps between keys for a finger to fall in.
            self.hits.push((rect(b.x - g / 2, b.y - g / 2, b.w + g, b.h + g), act));
        }
    }

    // ---- for the tests and the preview ----

    /// Draw it again, as if something had changed.
    pub fn dirty(&mut self) {
        self.dirty = true;
    }

    /// Tap what is called `a`, as a finger does.
    pub fn tap(&mut self, host: &mut dyn Host, a: Act) {
        self.tick(host);
        let r = self.hits.iter().rev().find(|h| h.1 == a).map(|h| h.0);
        let Some(r) = r else { panic!("{a:?} isn't on the screen") };
        self.down(host, 0, r.x + r.w / 2, r.y + r.h / 2, false, false, true);
        self.up(host, 0, true);
        self.tick(host);
    }

    /// Bring the keyboard up.
    pub fn show_keys(&mut self, host: &mut dyn Host) {
        self.keys = true;
        self.tick(host);
    }

    /// Tap `a` with the keyboard on the screen in use.
    pub fn tap_on(&mut self, host: &mut dyn Host, a: Act) {
        self.tick(host);
        let r = self.hits.iter().rev().find(|h| h.1 == a).map(|h| h.0);
        let Some(r) = r else { panic!("{a:?} isn't on the screen") };
        self.down(host, 0, r.x + r.w / 2, r.y + r.h / 2, false, false, false);
        self.up(host, 0, false);
        self.tick(host);
    }

    /// Tap key `k`, on whichever page of the keyboard it is.
    pub fn tap_key(&mut self, host: &mut dyn Host, k: Key) {
        for _ in 0..3 {
            self.tick(host);
            if self.hits.iter().any(|h| h.1 == Act::Key(k)) {
                break;
            }
            self.tap_on(host, Act::Key(Key::Page));
        }
        self.tap_on(host, Act::Key(k));
    }

    /// Where the letter at `at` of the text is.
    pub fn screen_point(&self, at: usize) -> (i32, i32) {
        let marks = self.bar.marks();
        let p = self.tabs[self.cur].point(at, &self.m, marks.as_ref()).unwrap_or_default();
        (p.0 + 2, p.1 + self.m.row / 2)
    }

    // ---- what the desktop is told ----

    /// The names of the icons, for the pointer.
    fn tip(&self, a: Act) -> Option<&'static str> {
        Some(match a {
            Act::Do(Cmd::Side) => "Side panel",
            Act::Do(Cmd::Split) => "Split view",
            Act::Do(Cmd::Find) => "Find and replace",
            Act::Do(Cmd::FindInFiles) => "Find in Files",
            Act::ClosePanel => "Back to the text",
            Act::Do(Cmd::Open) => "Open a file",
            Act::Do(Cmd::Undo) => "Undo",
            Act::Do(Cmd::Redo) => "Redo",
            Act::Do(Cmd::New) => "New file",
            Act::Do(Cmd::Save) => "Save",
            Act::Do(Cmd::FindNext) => "Next match",
            Act::Do(Cmd::FindPrevious) => "Previous match",
            Act::CloseTab(_) => "Close the tab",
            Act::CloseFind => "Close find",
            Act::Case => "Match capitals",
            Act::Word => "Whole words",
            Act::Regex => "Pattern (regex)",
            Act::More => "Replace too",
            Act::UpFolder => "The folder above",
            Act::Key(Key::Hide) => "Hide the keys",
            _ => return None,
        })
    }

    /// Lines for the desktop: what can be done, what is where, and facts for the tests.
    pub fn report(&self) -> String {
        let t = &self.tabs[self.cur];
        let d = &t.doc;
        let b = |v: bool| v as u8;
        let mut o = format!(
            "undo {}\nredo {}\nselected {}\ndirty {}\ntabs {}\nname {}\nline {}\ncolumn {}\nlines {}\nsheet {}\nfind {}\ntop {}\n",
            b(if self.panel.open { self.panel.can_undo(false) } else { d.can_undo() }), b(if self.panel.open { self.panel.can_undo(true) } else { d.can_redo() }), b(d.has_selected()), self.tabs.iter().filter(|t| t.doc.dirty()).count(), self.tabs.len(), t.name,
            d.line_of(d.at()) + 1, d.column(d.at()) + 1, d.lines(), self.sheet.as_ref().map_or("none", |s| s.name()), b(self.bar.open), t.top + 1
        );
        o.push_str(&format!("wrap {}\nside {}\nkeys {}\ntally {}\n", b(self.wrap), b(self.side), b(self.keys), self.tally()));
        let ticked = self.panel.job.as_ref().map_or(0, |j| j.ticked().0);
        o.push_str(&format!("panel {}\nbusy {}\nfound {}\nticked {ticked}\n", b(self.panel.open), b(self.panel.busy()), self.told().0));
        let offers: Vec<&str> = if self.keys && self.offers_h() > 0 { self.words.offers().iter().map(|o| o.text.as_str()).collect() } else { vec![] };
        o.push_str(&format!("offers {}\n", offers.join("|")));
        o.push_str(&format!("split {}\nright {}\ncolumn-mode {}\nmarks {}\n", b(self.split), b(self.right), b(self.column), d.marks().len()));
        let block = d.block().map_or("none".into(), |k| format!("{}x{}", k.lines().1 - k.lines().0 + 1, k.columns().len()));
        o.push_str(&format!("block {block}\n"));
        // To open the same files again when the desktop ended this program for its memory
        // (src/memkeep.rs): the folder, the name, the first line shown, the caret's line. And
        // how many tabs hold something that is in no file.
        o.push_str(&self.spot);
        o.push_str(&format!("loose {}\n", self.tabs.iter().filter(|t| t.place.is_empty() && !t.doc.is_empty()).count()));
        for (i, t) in self.tabs.iter().enumerate().filter(|(_, t)| !t.place.is_empty()) {
            o.push_str(&format!("tab {}\t{}\t{}\t{}\t{}\n", t.place, t.name, t.top, t.doc.line_of(t.doc.at()), b(i == self.cur)));
        }
        // (For the tests: the caret's line.)
        o.push_str(&format!("text {}\n", d.head(d.line_of(d.at()), 60).replace('\t', " ")));
        let whole = rect(0, 0, self.w, self.h);
        for (r, a) in &self.hits {
            let r = r.and(whole);
            if r.w <= 0 || r.h <= 0 || matches!(a, Act::Nothing) {
                continue;
            }
            let name = format!("{a:?}").replace(' ', "");
            o.push_str(&format!("hit {} {} {} {} {name}\n", r.x, r.y, r.w, r.h));
            if let Some(t) = self.tip(*a) {
                o.push_str(&format!("tip {} {} {} {} {t}\n", r.x, r.y, r.w, r.h));
            }
        }
        o
    }

    pub(crate) fn set_list_max(&mut self, v: i32) {
        self.list_max = v;
    }
}

/// The third modifier key, as `xhci::MOD_ALT`.
const ALT: u8 = 4;
/// Letters in text boxes.
const FIELD_SIZE: i32 = 22;

/// The folder above address `to`.
pub fn parent(to: &str) -> Option<String> {
    let (drive, path) = to.rsplit_once('|')?;
    if path.is_empty() {
        return None;
    }
    Some(format!("{drive}|{}", path.rsplit_once('/').map_or("", |p| p.0)))
}

/// One side of the text (there is one, or two in Split View).
#[derive(Clone, Copy)]
struct Pane {
    all: Rect,
    gutter: Rect,
    text: Rect,
    scroll: Rect,
}

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    tools: Rect,
    tabs: Rect,
    find: Rect,
    side: Rect,
    panes: [Pane; 2],
    /// Those of the side that is typed in.
    gutter: Rect,
    pub(crate) text: Rect,
    scroll: Rect,
    status: Rect,
    keys: Rect,
    size: i32,
    cell: f32,
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod tests;
