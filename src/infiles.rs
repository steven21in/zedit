//! Find in Files: goes through a folder, and the folders inside it, a small step at a time
//! so the window never waits, and Stop works at any moment.

use crate::doc;
use crate::find::{Finder, Query, Search, Template};
use crate::ui::{Entry, Host, Kind};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The most matches kept, and the most text shown with them.
const HITS_MAX: usize = 50_000;
const SHOWN_MAX: usize = 32 << 20;
/// A longer line is shown only around its first match.
const LINE_MAX: usize = 1000;
/// Bytes read in one step.
const PIECE: usize = 1 << 20;
/// The first bytes tell whether it is text.
const START: usize = 8192;

/// Which files are searched.
#[derive(Clone, Default)]
pub struct Which {
    /// "*.py; *.md" (none: all), "!*.log" for those to leave out.
    pub types: String,
    /// The folders inside it too.
    pub inside: bool,
    /// Leave out programs, pictures and the like.
    pub skip: bool,
}

/// A line with matches.
pub struct Line {
    /// Its number, from 0.
    pub no: usize,
    /// The line, or the part of it shown, and where in the file's text that begins.
    pub text: String,
    pub at: usize,
    pub hits: Vec<(u32, u32)>,
    pub ticked: bool,
}

/// A file with matches.
pub struct Found {
    pub place: String,
    pub name: String,
    /// `mark` of the text the matches are in.
    pub mark: u64,
    pub lines: Vec<Line>,
    /// Not a text file: it can be searched, but nothing in it is replaced.
    pub fixed: bool,
    /// Matches replaced in it.
    pub done: usize,
    /// Lines in the files before it.
    pub before: usize,
}

impl Found {
    pub fn hits(&self) -> usize {
        self.lines.iter().map(|l| l.hits.len()).sum()
    }

    /// The matches with a tick.
    pub fn ticked(&self) -> Vec<(u32, u32)> {
        self.lines.iter().filter(|l| l.ticked).flat_map(|l| l.hits.iter().copied()).collect()
    }

    pub fn is(&self, place: &str, name: &str) -> bool {
        same(&self.place, &self.name, place, name)
    }
}

/// Is it the same file? (Capitals don't count on our drives.)
pub fn same(place: &str, name: &str, place2: &str, name2: &str) -> bool {
    !place.is_empty() && place.eq_ignore_ascii_case(place2) && name.eq_ignore_ascii_case(name2)
}

/// A number that changes when `t` does.
pub fn mark(t: &[u8]) -> u64 {
    let step = |h: u64, w: u64| (h ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    let words = t.chunks_exact(8);
    let rest = words.remainder().iter().fold(1u64, |h, &b| h << 8 | b as u64);
    let h = words.fold(t.len() as u64, |h, w| step(h, u64::from_le_bytes(w.try_into().unwrap_or_default())));
    step(step(h, rest), 0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Looking,
    Done,
    Stopped,
    /// There were too many matches to go on.
    Full,
}

struct Reading {
    row: Entry,
    data: Vec<u8>,
    at: usize,
    odd: bool,
}

pub struct Job {
    pub query: Query,
    pub finder: Finder,
    which: Which,
    /// Folders still to go through, the next one last.
    folders: Vec<String>,
    /// The files of the folder it is in, with their numbers for the desktop.
    rows: vec::IntoIter<(usize, Entry)>,
    reading: Option<Reading>,
    search: Option<(Search, Entry, bool)>,
    pub files: Vec<Found>,
    pub state: State,
    /// The folder it is in.
    pub folder: String,
    /// Files searched, and files or folders that couldn't be.
    pub looked: usize,
    pub failed: usize,
    /// Why the folder to look in itself couldn't be read.
    pub why: String,
    /// Lines where the pattern took too long.
    pub slow: usize,
    pub hits: usize,
    shown: usize,
}

/// Does `name` fit a pattern with * and ? in it?
fn fits(p: &[char], name: &[char]) -> bool {
    let (mut i, mut k) = (0, 0);
    let mut star = None;
    while k < name.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, k));
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == name[k]) {
            (i, k) = (i + 1, k + 1);
        } else if let Some((s, from)) = star {
            star = Some((s, from + 1));
            (i, k) = (s + 1, from + 1);
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

/// Is a file called `name` one of `types`?
pub fn wanted(types: &str, name: &str) -> bool {
    let small = |t: &str| -> Vec<char> { t.chars().flat_map(char::to_lowercase).collect() };
    let name = small(name);
    let (mut asked, mut yes) = (false, false);
    for t in types.split([';', ',']).map(str::trim).filter(|t| !t.is_empty()) {
        let (not, t) = t.strip_prefix('!').map_or((false, t), |t| (true, t.trim()));
        // "py" and ".py" are meant as *.py.
        let mut p = small(t);
        if !p.iter().any(|c| matches!(c, '*' | '?')) && (p.first() == Some(&'.') || !p.contains(&'.')) {
            p.splice(0..0, if p.first() == Some(&'.') { vec!['*'] } else { vec!['*', '.'] });
        }
        if not {
            if fits(&p, &name) {
                return false;
            }
        } else {
            asked = true;
            yes |= fits(&p, &name);
        }
    }
    yes || !asked
}

/// Bytes that no text has at its start.
fn odd(b: &[u8]) -> bool {
    b.iter().take(START).any(|b| *b == 0) && !b.starts_with(&[0xFF, 0xFE]) && !b.starts_with(&[0xFE, 0xFF])
}

/// The lines of `text` that `hits` are in.
fn lines(text: &str, hits: &[(u32, u32)], ticked: bool) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    // The line of the match before: its number, start and end.
    let (mut no, mut start, mut end) = (0, 0, None);
    for &h in hits {
        let at = h.0 as usize;
        if let (Some(e), Some(l)) = (end, out.last_mut())
            && at <= e
        {
            l.hits.push(h);
            continue;
        }
        let part = &text[start..at];
        no += part.bytes().filter(|&b| b == b'\n').count();
        start += part.rfind('\n').map_or(0, |i| i + 1);
        let stop = text[at..].find('\n').map_or(text.len(), |i| at + i);
        end = Some(stop);
        let near = |mut i: usize| {
            while !text.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        let from = if stop - start > LINE_MAX && at - start > 100 { near(at - 60) } else { start };
        let to = near(stop.min(from + LINE_MAX));
        out.push(Line { no, text: text[from..to].into(), at: from, hits: vec![h], ticked });
    }
    out
}

impl Job {
    /// Err: what is wrong with the pattern.
    pub fn new(query: &Query, folder: &str, which: Which) -> Result<Job, String> {
        Ok(Job {
            finder: Finder::new(query)?,
            query: query.clone(),
            which,
            folders: vec![folder.into()],
            rows: Vec::new().into_iter(),
            reading: None,
            search: None,
            files: Vec::new(),
            state: State::Looking,
            folder: folder.into(),
            looked: 0,
            failed: 0,
            why: String::new(),
            slow: 0,
            hits: 0,
            shown: 0,
        })
    }

    pub fn stop(&mut self) {
        if self.state == State::Looking {
            self.end(State::Stopped);
        }
    }

    fn end(&mut self, s: State) {
        self.state = s;
        (self.reading, self.search) = (None, None);
        self.folders = Vec::new();
        self.rows = Vec::new().into_iter();
    }

    /// One small step on. `unsaved`: the text of a file that is open with changes.
    pub fn step(&mut self, host: &mut dyn Host, unsaved: &dyn Fn(&str, &str) -> Option<String>) {
        if self.state != State::Looking {
            return;
        }
        if let Some((s, _, _)) = &mut self.search {
            s.step(&self.finder);
            if s.done && let Some((s, e, fixed)) = self.search.take() {
                self.searched(s, e, fixed);
            }
            return;
        }
        if self.reading.is_some() {
            return self.read_on(host);
        }
        if let Some((k, row)) = self.rows.next() {
            if self.which.skip && row.kind == Kind::Other || !wanted(&self.which.types, &row.name) {
                return;
            }
            if let Some(t) = unsaved(&row.to, &row.name) {
                return self.search_in(t, row, false);
            }
            match host.look(k) {
                Some(n) => self.reading = Some(Reading { row, data: vec![0; n], at: 0, odd: false }),
                None => self.failed += 1,
            }
            return;
        }
        let Some(to) = self.folders.pop() else { return self.end(State::Done) };
        match host.walk(&to) {
            Ok(rows) => {
                if self.which.inside {
                    self.folders.extend(rows.iter().filter(|r| r.kind == Kind::Folder).rev().map(|r| r.to.clone()));
                }
                self.rows = rows.into_iter().enumerate().filter(|r| r.1.kind != Kind::Folder).collect::<Vec<_>>().into_iter();
            }
            Err(e) if self.looked + self.failed == 0 && self.folder == to => self.why = e,
            Err(_) => self.failed += 1,
        }
        self.folder = to;
    }

    fn read_on(&mut self, host: &mut dyn Host) {
        let Some(r) = &mut self.reading else { return };
        if r.at < r.data.len() {
            let to = r.data.len().min(if r.at == 0 { START } else { r.at + PIECE });
            if !host.look_read(r.at, &mut r.data[r.at..to]) {
                self.failed += 1;
                self.reading = None;
                return;
            }
            if r.at == 0 && odd(&r.data[..to]) {
                if self.which.skip {
                    self.reading = None;
                    return;
                }
                r.odd = true;
            }
            r.at = to;
            if to < r.data.len() {
                return;
            }
        }
        let Some(r) = self.reading.take() else { return };
        match doc::read(r.data) {
            Some((t, ..)) => self.search_in(t, r.row, r.odd),
            None => self.failed += 1,
        }
    }

    fn search_in(&mut self, text: String, row: Entry, fixed: bool) {
        let n = text.len();
        self.search = Some((Search::new(text, 0..n), row, fixed));
    }

    fn searched(&mut self, mut s: Search, e: Entry, fixed: bool) {
        self.looked += 1;
        self.slow += s.stopped;
        // (A file with only some of its matches could not be told from a whole one.)
        if self.hits + s.hits.len() > HITS_MAX {
            if !self.files.is_empty() {
                return self.end(State::Full);
            }
            s.hits.truncate(HITS_MAX);
        }
        if s.hits.is_empty() {
            return;
        }
        let lines = lines(&s.text, &s.hits, !fixed);
        self.hits += s.hits.len();
        self.shown += lines.iter().map(|l| l.text.len()).sum::<usize>();
        let before = self.files.last().map_or(0, |f| f.before + f.lines.len());
        self.files.push(Found { mark: mark(s.text.as_bytes()), place: e.to, name: e.name, lines, fixed, done: 0, before });
        if self.shown > SHOWN_MAX || self.hits >= HITS_MAX {
            self.end(State::Full);
        }
    }

    /// The text of file `i` is `text` now: look again, there only. `done`: how many matches
    /// were just replaced in it (none: they were put back).
    pub fn again(&mut self, i: usize, text: String, done: usize) {
        let n = text.len();
        let mut s = Search::new(text, 0..n);
        while !s.done {
            s.step(&self.finder);
        }
        s.hits.truncate(HITS_MAX);
        let f = &mut self.files[i];
        f.lines = lines(&s.text, &s.hits, done == 0);
        f.mark = mark(s.text.as_bytes());
        f.done = if done == 0 { 0 } else { f.done + done };
        let mut before = 0;
        for f in &mut self.files {
            f.before = before;
            before += f.lines.len();
        }
        self.hits = self.files.iter().map(Found::hits).sum();
    }

    /// The matches with a tick, and the files they are in.
    pub fn ticked(&self) -> (usize, usize) {
        self.files.iter().fold((0, 0), |(n, k), f| {
            let t: usize = f.lines.iter().filter(|l| l.ticked).map(|l| l.hits.len()).sum();
            (n + t, k + (t > 0) as usize)
        })
    }

    /// The new text of match `hit`, to show beside it. None: it can't be told from its line alone.
    pub fn preview(&self, l: &Line, hit: (u32, u32), with: &Template) -> Option<String> {
        let (a, b) = ((hit.0 as usize).checked_sub(l.at)?, (hit.1 as usize).checked_sub(l.at)?);
        self.finder.preview(&l.text, a..b, with)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Fake, HOME};
    use alloc::format;

    fn which(types: &str) -> Which {
        Which { types: types.into(), inside: true, skip: true }
    }

    fn look(h: &mut Fake, q: &str, w: Which) -> Job {
        let mut j = Job::new(&Query { text: q.into(), regex: true, ..Default::default() }, HOME, w).unwrap();
        while j.state == State::Looking {
            j.step(h, &|_, n| (n == "open.txt").then(|| "red, not saved".into()));
        }
        j
    }

    fn names(j: &Job) -> Vec<String> {
        j.files.iter().map(|f| format!("{}/{}:{}", f.place.rsplit(['|', '/']).next().unwrap(), f.name, f.hits())).collect()
    }

    #[test]
    fn file_types() {
        assert!(wanted("", "a.py") && wanted(" ; ", "a"));
        assert!(wanted("*.py; *.md", "A.PY") && wanted("*.py,*.md", "x.y.md") && !wanted("*.py", "a.pyc"));
        assert!(wanted("py", "a.py") && wanted(".py", "a.py") && !wanted("py", "copy"));
        assert!(wanted("notes.txt", "Notes.txt") && !wanted("notes.txt", "my notes.txt"));
        assert!(wanted("a*b*c", "aXbXbc") && !wanted("a*b*c", "aXc") && wanted("log-??.txt", "log-07.txt") && !wanted("log-??.txt", "log-7.txt"));
        assert!(!wanted("!*.log", "a.log") && wanted("!*.log", "a.txt") && !wanted("*.t*; !*.txt", "a.txt"));
    }

    #[test]
    fn folders_and_kinds_of_files() {
        let mut h = Fake::new(1, 1, &[
            ("a.txt", b"red\r\nblue\r\nred red\r\n"), ("b.py", b"# red"), ("none.txt", b"blue"), ("open.txt", b"blue"), ("pic.png", b"red"),
            ("odd.txt", b"red\0\0"), ("empty.txt", b""), ("backup/deep/c.txt", b"\xFF\xFEr\0e\0d\0"), ("backup/half.txt", b"\xFF\xFEr"),
        ]);
        let j = look(&mut h, "red", which(""));
        assert_eq!(names(&j), ["Documents/a.txt:3", "Documents/b.py:1", "Documents/open.txt:1", "deep/c.txt:1"]);
        assert_eq!((j.hits, j.looked, j.failed, j.state), (6, 6, 1, State::Done));
        let l = &j.files[0].lines;
        assert_eq!((l.len(), l[1].no, l[1].text.as_str(), l[1].at, l[1].hits.len()), (2, 2, "red red", 9, 2));
        assert_eq!(j.files.iter().map(|f| f.before).collect::<Vec<_>>(), [0, 2, 3, 4]);
        assert_eq!(names(&look(&mut h, "red", which("*.py"))), ["Documents/b.py:1"]);
        assert_eq!(look(&mut h, "red", Which { inside: false, ..which("*.txt") }).files.len(), 2);
        // Everything: what isn't text is found, but never ticked.
        let j = look(&mut h, "red", Which { skip: false, ..which("") });
        assert_eq!(j.files.iter().filter(|f| f.fixed).map(|f| f.name.as_str()).collect::<Vec<_>>(), ["odd.txt"]);
        assert_eq!(j.ticked(), (7, 5));
    }

    #[test]
    fn a_folder_that_is_gone() {
        let mut h = Fake::new(1, 1, &[]);
        let mut j = Job::new(&Query { text: "x".into(), ..Default::default() }, "gone|USB|", which("")).unwrap();
        while j.state == State::Looking {
            j.step(&mut h, &|_, _| None);
        }
        assert!(j.why.contains("isn't there") && j.failed == 0);
    }

    #[test]
    fn a_long_line_is_shown_around_its_match() {
        let t = format!("{}needle{}\nneedle", "\u{e4}".repeat(5000), "x".repeat(5000));
        let mut h = Fake::new(1, 1, &[("a.txt", t.as_bytes())]);
        let j = look(&mut h, "needle", which(""));
        let l = &j.files[0].lines;
        assert!(l[0].text.len() <= LINE_MAX && l[0].text.contains("needle"));
        assert_eq!((l[1].no, l[1].text.as_str()), (1, "needle"));
        assert_eq!(j.preview(&l[0], l[0].hits[0], &Template::new("<$0>", true)).as_deref(), Some("<needle>"));
    }

    #[test]
    fn stop_and_too_much() {
        let mut h = Fake::new(1, 1, &[("a.txt", b"x"), ("b.txt", "x".repeat(HITS_MAX).as_bytes()), ("c.txt", b"x")]);
        let j = look(&mut h, "x", which(""));
        assert_eq!((j.state, j.files.len()), (State::Full, 1));
        let mut j = Job::new(&Query { text: "x".into(), ..Default::default() }, HOME, which("")).unwrap();
        for _ in 0..4 {
            j.step(&mut h, &|_, _| None);
        }
        j.stop();
        j.step(&mut h, &|_, _| None);
        assert_eq!((j.state, j.files.len()), (State::Stopped, 1));
        assert!(Job::new(&Query { text: "(".into(), regex: true, ..Default::default() }, HOME, which("")).is_err());
    }

    #[test]
    fn a_mark_tells_texts_apart() {
        let t = b"0123456789abcdef0123".to_vec();
        for i in 0..t.len() {
            let mut u = t.clone();
            u[i] ^= 1;
            assert_ne!(mark(&t), mark(&u));
            assert_ne!(mark(&t), mark(&t[..i]));
        }
        assert_ne!(mark(b"\0"), mark(b"\0\0"));
    }
}
