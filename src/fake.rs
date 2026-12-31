//! A desktop to test against: one drive with files in memory. (The preview uses it too,
//! so what it needs comes by `super`.)

use super::canvas::Rect;
use super::ui::{Entry, Host};
use std::collections::BTreeMap;

pub struct Fake {
    /// Address and name of each file ("Stick|USB|Documents/a.txt" is "a.txt" in there).
    pub files: BTreeMap<String, Vec<u8>>,
    pub clip: String,
    pub kept: String,
    pub now: u64,
    pub px: Vec<u32>,
    pub shown: Vec<Rect>,
    /// The files of the folder walked last, and the one being looked at.
    walked: Vec<String>,
    looked: String,
    /// What the on-screen keyboard taught, and its choices.
    pub taught: Vec<String>,
    pub wants: u64,
}

pub const HOME: &str = "Stick|USB|Documents";

impl Fake {
    pub fn new(w: i32, h: i32, files: &[(&str, &[u8])]) -> Fake {
        let files = files.iter().map(|(n, d)| (format!("{HOME}/{n}"), d.to_vec())).collect();
        Fake { files, clip: String::new(), kept: String::new(), now: 1000, px: vec![0; (w * h) as usize], shown: vec![], walked: vec![], looked: String::new(), taught: vec![], wants: 7 }
    }

    pub fn file(&self, name: &str) -> &[u8] {
        &self.files[&format!("{HOME}/{name}")]
    }
}

/// As the desktop does it: "0|Documents" is the same folder, by the drive's number.
fn lasting(to: &str) -> String {
    to.strip_prefix("0|").map_or(to.into(), |p| format!("Stick|USB|{p}"))
}

impl Host for Fake {
    fn list(&mut self, to: &str) -> Result<Vec<Entry>, String> {
        let row = |l: String| Entry::from_line(&l).unwrap();
        if to == "places" {
            return Ok(vec![row("folder\t0\t\tDocuments\t0|Documents".into()), row("folder\t0\t\tDownloads\t0|Downloads".into()), row("drive\t9\tUSB\tStick\t0|".into())]);
        }
        let dir = lasting(to);
        let mut out = vec![];
        if dir.ends_with("Documents") {
            out.push(row(format!("folder\t0\t24/12/2026 09:10\tbackup\t{to}/backup")));
        }
        for (p, d) in &self.files {
            let (at, name) = p.rsplit_once('/').unwrap();
            if to.is_empty() {
                out.push(row(format!("recent\t{}\t24/12/2026 09:12\t{name}\t0|Documents", d.len())));
            } else if at == dir {
                out.push(row(format!("file\t{}\t24/12/2026 09:12\t{name}\t{to}", d.len())));
            }
        }
        Ok(out)
    }
    fn walk(&mut self, to: &str) -> Result<Vec<Entry>, String> {
        let dir = lasting(to);
        let mut out: Vec<Entry> = vec![];
        self.walked.clear();
        if !dir.starts_with("Stick|") {
            return Err("This folder isn't there any more.".into());
        }
        for p in self.files.keys() {
            let Some(rest) = p.strip_prefix(&format!("{dir}/")) else { continue };
            if let Some((sub, _)) = rest.split_once('/')
                && !out.iter().any(|e| e.name == sub)
            {
                out.push(Entry::from_line(&format!("folder\t0\t\t{sub}\t{dir}/{sub}")).unwrap());
                self.walked.push(String::new());
            }
        }
        for (p, d) in &self.files {
            if let Some((at, name)) = p.rsplit_once('/')
                && at == dir
            {
                let kind = if name.ends_with(".png") { "other" } else { "file" };
                out.push(Entry::from_line(&format!("{kind}\t{}\t\t{name}\t{dir}", d.len())).unwrap());
                self.walked.push(p.clone());
            }
        }
        Ok(out)
    }
    fn look(&mut self, k: usize) -> Option<usize> {
        self.looked = self.walked.get(k)?.clone();
        self.files.get(&self.looked).map(Vec::len)
    }
    fn look_read(&mut self, at: usize, out: &mut [u8]) -> bool {
        let part = self.files.get(&self.looked).and_then(|d| d.get(at..at + out.len()));
        part.map(|p| out.copy_from_slice(p)).is_some()
    }
    fn read(&mut self, to: &str, name: &str, _quiet: bool) -> Result<(String, Vec<u8>), String> {
        let at = lasting(to);
        self.files.get(&format!("{at}/{name}")).map(|d| (at, d.clone())).ok_or("That file isn't there any more.".into())
    }
    fn save(&mut self, to: &str, name: &str, over: bool, data: &[u8], _quiet: bool) -> Result<String, String> {
        let at = lasting(to);
        let p = format!("{at}/{name}");
        if self.files.contains_key(&p) && !over {
            return Err("There is a file with this name already.".into());
        }
        self.files.insert(p, data.to_vec());
        Ok(at)
    }
    fn copy(&mut self, t: &str) {
        self.clip = t.into();
    }
    fn paste(&mut self) -> Option<String> {
        Some(self.clip.clone()).filter(|t| !t.is_empty())
    }
    fn keep(&mut self, t: &str) {
        self.kept = t.into();
    }
    fn kept(&mut self) -> String {
        self.kept.clone()
    }
    fn words(&mut self) -> &'static [u8] {
        static WORDS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        WORDS.get_or_init(|| std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/shared/assets/words.bin")).unwrap())
    }
    fn typing(&mut self) -> u64 {
        self.wants
    }
    fn learn(&mut self, line: &str) {
        self.taught.push(line.into());
    }
    fn now(&mut self) -> u64 {
        self.now += 1;
        self.now
    }
    fn px(&mut self) -> &mut [u32] {
        &mut self.px
    }
    fn present(&mut self, r: Rect) {
        self.shown.push(r);
    }
}
