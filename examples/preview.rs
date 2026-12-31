//! Draws the editor on a PC into PPM pictures, to look at a change without Zarus OS:
//! `cargo run --release --example preview --target x86_64-unknown-linux-gnu -- OUT_DIR`

use editcore::keys::Key;
use editcore::ui::{Act, App, Cmd};
use editcore::{canvas, ui};
use std::io::Write;

#[path = "../src/fake.rs"]
mod fake;
use fake::{Fake, HOME};

const PY: &str = "\"\"\"Copy photos off a stick and sort them by day.\"\"\"\nfrom pathlib import Path\nimport re, shutil, sys\n\nSTAMP = re.compile(r\"(\\d{4})-(\\d{2})-(\\d{2})\")\n\ndef day_folder(name: str, root: Path) -> Path:\n    found = STAMP.search(name)\n    if not found:\n        return root / \"undated\"\n    year, month, day = found.groups()\n    return root / year / f\"{month}-{day}\"\n";

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let mut log = String::new();
    for i in 0..40 {
        log.push_str(&format!("2026-12-{:02} 07:{:02} {}\r\n", 24 - i / 4, 15 + i, ["camera  ready in 212 ms", "wifi    14 networks found", "sound   volume 40", "touch   panel answered, then a long line that goes on and on until it no longer fits into the window at all, so it has to wrap or be cut off"][i % 4]));
    }
    let shot = |name: &str, f: &dyn Fn(&mut App, &mut Fake)| {
        let (w, h) = (1700, 930);
        let mut host = Fake::new(w, h, &[("sort_photos.py", PY.as_bytes()), ("system.log", log.as_bytes()), ("firewall.ini", b"[rules]\r\nallow = 1\r\n")]);
        let mut a = App::new(&mut host, 1200);
        a.resize(w, h);
        a.tick(&mut host);
        for n in ["sort_photos.py", "firewall.ini", "system.log"] {
            a.open(&mut host, HOME, n);
        }
        f(&mut a, &mut host);
        for _ in 0..5 {
            a.tick(&mut host);
        }
        let t = std::time::Instant::now();
        a.dirty();
        a.tick(&mut host);
        println!("{name}: drawn in {:?}", t.elapsed());
        let mut b = format!("P6 {w} {h} 255\n").into_bytes();
        host.px.iter().for_each(|p| b.extend_from_slice(&p.to_be_bytes()[1..]));
        std::fs::File::create(format!("{out}/{name}.ppm")).unwrap().write_all(&b).unwrap();
    };
    let typed = |a: &mut App, h: &mut Fake, t: &str| t.chars().for_each(|c| a.key(h, c));
    shot("text", &|a, h| {
        a.go_tab(0);
        a.command(h, Cmd::Wrap);
        typed(a, h, "x\u{8}");
        a.edit_key(h, 1, 0x4D);
    });
    shot("replace", &|a, h| {
        a.command(h, Cmd::Replace);
        a.bar.query.regex = true;
        typed(a, h, "(\\d{4})-(\\d\\d)-(\\d\\d)\t$3/$2/$1");
    });
    shot("find-wrap", &|a, h| {
        a.command(h, Cmd::Wrap);
        a.command(h, Cmd::Find);
        typed(a, h, "wifi");
    });
    shot("suggestions", &|a, h| {
        a.command(h, Cmd::New);
        typed(a, h, "Dear all,\r\rthe demo is moved to ");
        a.show_keys(h);
        "tomorow".chars().for_each(|c| a.tap_key(h, Key::Char(c)));
    });
    shot("touch", &|a, h| {
        a.go_tab(0);
        a.tick(h);
        let at = a.screen_point(60);
        a.down(h, 0, at.0, at.1, false, false, false);
        h.now += 600;
        a.tick(h);
        a.up(h, 0, false);
    });
    shot("open", &|a, h| {
        a.command(h, Cmd::Open);
        a.tap(h, Act::Row(1));
    });
    shot("save", &|a, h| {
        a.command(h, Cmd::New);
        typed(a, h, "hello");
        a.command(h, Cmd::Save);
    });
    shot("unsaved", &|a, h| {
        typed(a, h, "hello");
        a.command(h, Cmd::CloseTab);
    });
    shot("in-files", &|a, h| {
        for (n, t) in [("backup/weekly.py", "import sys\nfrom sort import copy_all\n\n\tmoved = copy_all(stick, archive)\n# copy_logs runs after the photos\n"), ("notes.md", "- try copy_all with the new stick\n"), ("tools/stick.py", "def copy_file(name, target):\n    copy_file(name, spare)\n")] {
            h.files.insert(format!("{HOME}/{n}"), t.as_bytes().to_vec());
        }
        a.bar.query.regex = true;
        a.command(h, Cmd::FindInFiles);
        typed(a, h, "copy_(all|file|logs)\tsave_$1\t*.py; *.md\r");
        for _ in 0..20 {
            a.tick(h);
        }
        a.act(h, Act::TickFile(1));
        a.key(h, '\u{2193}');
    });
    shot("column", &|a, h| {
        a.go_tab(2);
        a.command(h, Cmd::Column);
        a.tab().doc.set_block(editcore::doc::Block { from: (3, 11), at: (12, 16) });
        a.tab().doc.toggle_mark(5);
        a.dirty();
    });
    shot("split", &|a, h| {
        a.go_tab(0);
        a.command(h, Cmd::Split);
        for l in [4, 6] {
            a.tab().doc.toggle_mark(l);
        }
        a.tab().doc.put(158, 158);
        a.command(h, Cmd::OtherSide);
        a.go_tab(2);
        a.command(h, Cmd::OtherSide);
    });
    shot("help", &|a, h| a.command(h, Cmd::PatternHelp));
}
