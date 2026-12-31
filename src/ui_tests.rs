use super::*;
use crate::fake::{Fake, HOME};

const W: i32 = 1700;
const H: i32 = 930;

fn app(files: &[(&str, &[u8])]) -> (App, Fake) {
    let mut h = Fake::new(W, H, files);
    let mut a = App::new(&mut h, 1200);
    a.resize(W, H);
    a.tick(&mut h);
    for (n, _) in files {
        assert!(a.open(&mut h, HOME, n));
    }
    run(&mut a, &mut h);
    (a, h)
}

fn run(a: &mut App, h: &mut Fake) {
    for _ in 0..20 {
        a.tick(h);
    }
}

fn typed(a: &mut App, h: &mut Fake, t: &str) {
    t.chars().for_each(|c| a.key(h, c));
    run(a, h);
}

fn text(a: &mut App) -> String {
    let d = &a.tab().doc;
    d.part(0..d.len())
}

fn fact(a: &App, k: &str) -> String {
    a.report().lines().find_map(|l| l.strip_prefix(&format!("{k} ")).map(String::from)).unwrap_or_default()
}

#[test]
fn type_save_and_open_again() {
    let (mut a, mut h) = app(&[]);
    typed(&mut a, &mut h, "one\r\ttwo");
    assert_eq!((fact(&a, "dirty").as_str(), fact(&a, "line").as_str()), ("1", "2"));
    a.command(&mut h, Cmd::Save);
    assert_eq!(fact(&a, "sheet"), "save");
    // The name's first part is selected: it is typed over.
    typed(&mut a, &mut h, "notes");
    a.tap(&mut h, Act::Yes);
    assert_eq!((h.file("notes.txt"), fact(&a, "sheet").as_str(), fact(&a, "dirty").as_str()), (b"one\r\n\ttwo".as_slice(), "none", "0"));
    // Saved again without a question.
    typed(&mut a, &mut h, "!");
    a.edit_key(&mut h, CTRL, 0x16);
    assert_eq!(h.file("notes.txt"), b"one\r\n\ttwo!");
    // Open finds the tab that has it, by whichever name its folder goes.
    a.command(&mut h, Cmd::New);
    typed(&mut a, &mut h, "x");
    a.command(&mut h, Cmd::Open);
    a.tap(&mut h, Act::Row(0));
    a.tap(&mut h, Act::Row(0));
    assert_eq!((a.tabs.len(), a.cur), (2, 0));
}

#[test]
fn a_taken_name_is_asked_about() {
    let (mut a, mut h) = app(&[("a.txt", b"old")]);
    a.command(&mut h, Cmd::New);
    typed(&mut a, &mut h, "new");
    a.command(&mut h, Cmd::SaveAs);
    typed(&mut a, &mut h, "a");
    a.tap(&mut h, Act::Yes);
    assert_eq!((h.file("a.txt"), fact(&a, "sheet").as_str()), (b"old".as_slice(), "save"));
    a.tap(&mut h, Act::Yes);
    assert_eq!(h.file("a.txt"), b"new");
    // A name no drive takes.
    a.command(&mut h, Cmd::SaveAs);
    typed(&mut a, &mut h, "b?");
    a.tap(&mut h, Act::Yes);
    assert_eq!((fact(&a, "sheet").as_str(), h.files.len()), ("save", 1));
}

#[test]
fn unsaved_work_is_never_lost_silently() {
    let (mut a, mut h) = app(&[("a.txt", b"a"), ("b.txt", b"b")]);
    typed(&mut a, &mut h, "2");
    a.go_tab(0);
    typed(&mut a, &mut h, "1");
    a.close();
    assert!(!a.quit);
    a.tap(&mut h, Act::Cancel);
    a.close();
    a.tap(&mut h, Act::Yes);
    assert_eq!((a.quit, h.file("a.txt"), h.file("b.txt")), (true, b"1a".as_slice(), b"2b".as_slice()));
    // One tab: don't save.
    let (mut a, mut h) = app(&[("a.txt", b"a")]);
    typed(&mut a, &mut h, "1");
    a.edit_key(&mut h, CTRL, 0x1A);
    a.tap(&mut h, Act::No);
    assert_eq!((h.file("a.txt"), a.tabs.len(), text(&mut a).as_str()), (b"a".as_slice(), 1, ""));
    // A new text has to get its name before the window closes.
    typed(&mut a, &mut h, "kept");
    a.close();
    a.tap(&mut h, Act::Yes);
    assert_eq!((a.quit, fact(&a, "sheet").as_str()), (false, "save"));
    a.tap(&mut h, Act::Yes);
    assert!(a.quit);
    assert_eq!(h.file("Untitled.txt"), b"kept");
}

#[test]
fn find_as_it_is_typed() {
    let (mut a, mut h) = app(&[("a.txt", b"red blue red\ngreen red")]);
    a.edit_key(&mut h, CTRL, 0x09);
    typed(&mut a, &mut h, "red");
    assert_eq!((fact(&a, "tally").as_str(), a.tab().doc.selected()), ("1 of 3", 0..3));
    typed(&mut a, &mut h, "\r");
    assert_eq!((fact(&a, "tally").as_str(), a.tab().doc.selected()), ("2 of 3", 9..12));
    a.edit_key(&mut h, 0, 0x3C);
    a.edit_key(&mut h, 0, 0x3C);
    assert_eq!(fact(&a, "tally"), "1 of 3");
    a.edit_key(&mut h, SHIFT, 0x3C);
    assert_eq!(fact(&a, "tally"), "3 of 3");
    typed(&mut a, &mut h, "x");
    assert_eq!(fact(&a, "tally"), "No matches");
    typed(&mut a, &mut h, "\u{1b}");
    assert_eq!(fact(&a, "find"), "0");
    typed(&mut a, &mut h, "!");
    assert_eq!(text(&mut a), "red blue red\ngreen !");
}

#[test]
fn replace_with_groups_and_undo_in_one_step() {
    let (mut a, mut h) = app(&[("a.txt", b"2026-12-24 a\r\n2025-01-02 b\r\n"), ("b.txt", b"on 2024-05-06")]);
    a.go_tab(0);
    a.edit_key(&mut h, CTRL, 0x0B);
    a.tap(&mut h, Act::Regex);
    typed(&mut a, &mut h, r"(\d{4})-(\d\d)-(\d\d)");
    typed(&mut a, &mut h, "\t$3/$2/$1");
    assert_eq!(fact(&a, "tally"), "1 of 2");
    a.tap(&mut h, Act::Replace);
    assert_eq!((text(&mut a).as_str(), fact(&a, "tally").as_str()), ("24/12/2026 a\n2025-01-02 b\n", "1 of 1"));
    a.command(&mut h, Cmd::Undo); // (in the text box, whose undo this is)
    a.tap(&mut h, Act::AllFiles);
    a.focus = Focus::Text;
    a.command(&mut h, Cmd::Undo);
    run(&mut a, &mut h);
    assert_eq!(text(&mut a), "2026-12-24 a\n2025-01-02 b\n");
    // In every open file, and all of it back at once.
    a.bar.with.set("$3/$2/$1");
    a.new_template();
    a.tap(&mut h, Act::ReplaceAll);
    assert_eq!(text(&mut a), "24/12/2026 a\n02/01/2025 b\n");
    a.go_tab(1);
    assert_eq!(text(&mut a), "on 06/05/2024");
    a.command(&mut h, Cmd::Undo);
    assert_eq!(text(&mut a), "on 2024-05-06");
    a.go_tab(0);
    assert_eq!((text(&mut a).as_str(), a.tab().doc.dirty()), ("2026-12-24 a\n2025-01-02 b\n", false));
    a.command(&mut h, Cmd::Redo);
    a.go_tab(1);
    assert_eq!(text(&mut a), "on 06/05/2024");
}

#[test]
fn replace_in_the_selection_only() {
    let (mut a, mut h) = app(&[("a.txt", b"a a\na a\na a")]);
    a.tab().doc.put(7, 4);
    a.open_find(true);
    a.bar.find.set("a");
    a.new_pattern();
    a.bar.with.set("bb");
    a.new_template();
    a.tab().doc.put(7, 4);
    a.act(&mut h, Act::Within);
    run(&mut a, &mut h);
    a.tap(&mut h, Act::ReplaceAll);
    assert_eq!(text(&mut a), "a a\nbb bb\na a");
    // Matches of nothing go on instead of piling up in one place.
    a.act(&mut h, Act::Within);
    a.bar.query.regex = true;
    a.bar.find.set("$");
    a.bar.with.set(";");
    a.tab().doc.put(0, 0);
    a.new_pattern();
    run(&mut a, &mut h);
    a.tap(&mut h, Act::Replace);
    a.tap(&mut h, Act::Replace);
    assert_eq!(text(&mut a), "a a;\nbb bb;\na a");
}

#[test]
fn a_wrong_pattern_says_why_and_replaces_nothing() {
    let (mut a, mut h) = app(&[("a.txt", b"aaa")]);
    a.open_find(true);
    a.bar.query.regex = true;
    typed(&mut a, &mut h, "(a");
    assert!(a.bar.error.contains("never closed"));
    a.tap(&mut h, Act::ReplaceAll);
    typed(&mut a, &mut h, ")\t$2");
    assert!(a.bar.error.contains("no group $2"), "{}", a.bar.error);
    a.tap(&mut h, Act::ReplaceAll);
    a.tap(&mut h, Act::Replace);
    assert_eq!(text(&mut a), "aaa");
}

#[test]
fn fingers_and_the_pointer() {
    let long = "one two three\n".repeat(200);
    let (mut a, mut h) = app(&[("a.txt", long.as_bytes())]);
    // A finger scrolls, and leaves the caret alone.
    let (x, y) = a.screen_point(16 * 14);
    a.down(&mut h, 0, x, y, false, false, true);
    for i in 1..10 {
        h.now += 10;
        a.moved(&mut h, 0, x, y - i * 30);
    }
    a.up(&mut h, 0, true);
    run(&mut a, &mut h);
    assert!(fact(&a, "top").parse::<usize>().unwrap() > 5);
    assert_eq!(fact(&a, "line"), "1");
    a.fling = None;
    // The pointer selects.
    let first = a.tab().top + 2;
    let at = first * 14;
    let (p, q) = (a.screen_point(at), a.screen_point(at + 7));
    h.now += 1000;
    a.down(&mut h, 15, p.0, p.1, true, false, true);
    a.moved(&mut h, 15, q.0, q.1);
    a.up(&mut h, 15, true);
    assert_eq!(a.tab().doc.selected(), at..at + 7);
    // Two taps take a word; the pill's Copy copies it.
    h.now += 1000;
    let p = a.screen_point(at + 5);
    for _ in 0..2 {
        a.down(&mut h, 0, p.0, p.1, false, false, true);
        a.up(&mut h, 0, true);
    }
    a.tap(&mut h, Act::Do(Cmd::Copy));
    assert_eq!(h.clip, "two");
    // Without a real keyboard a tap brings the keys, and they type.
    h.now += 1000;
    let p = a.screen_point(at);
    a.down(&mut h, 0, p.0, p.1, false, false, false);
    a.up(&mut h, 0, false);
    run(&mut a, &mut h);
    assert_eq!(fact(&a, "keys"), "1");
    a.shift = true;
    let key = a.hits.iter().find(|k| k.1 == Act::Key(Key::Char('q'))).unwrap().0;
    a.down(&mut h, 0, key.x + 9, key.y + 9, false, false, false);
    a.up(&mut h, 0, false);
    assert!(a.tab().doc.part(at..at + 4).starts_with("q") || a.tab().doc.part(at..at + 4).starts_with("Q"));
}

#[test]
fn only_what_changed_is_shown() {
    let (mut a, mut h) = app(&[("a.txt", b"one\ntwo\nthree")]);
    h.shown.clear();
    typed(&mut a, &mut h, "x");
    let r = h.shown[0];
    assert!(h.shown.iter().all(|r| r.h < H), "{:?}", h.shown);
    assert!(r.w > 0);
    // Left alone, nothing is drawn after a while.
    h.now += 20_000;
    run(&mut a, &mut h);
    h.shown.clear();
    for _ in 0..20 {
        h.now += 500;
        a.tick(&mut h);
    }
    assert!(h.shown.is_empty());
    assert_eq!(a.wait(h.now), 1000);
}

#[test]
fn settings_are_kept() {
    let (mut a, mut h) = app(&[]);
    a.command(&mut h, Cmd::Wrap);
    a.command(&mut h, Cmd::ZoomIn);
    a.act(&mut h, Act::Regex);
    let b = App::new(&mut h, 1200);
    assert_eq!((b.wrap, b.size, b.bar.query.regex, b.side), (true, SIZE + 2, true, true));
}

#[test]
fn odd_files_are_handled() {
    let (mut a, mut h) = app(&[("a.bin", b"\0\x01\xFF\x80"), ("empty.txt", b"")]);
    a.go_tab(0);
    typed(&mut a, &mut h, "x\u{8}");
    a.command(&mut h, Cmd::Save);
    assert_eq!(h.file("a.bin"), b"\0\x01\xFF\x80");
    h.files.insert(format!("{HOME}/half.txt"), b"\xFF\xFEa".to_vec());
    assert!(!a.open(&mut h, HOME, "half.txt"));
    assert!(!a.open(&mut h, HOME, "gone.txt"));
    assert_eq!(a.tabs.len(), 2);
    // Every size of window can be drawn.
    for (w, hh) in [(1, 1), (200, 60), (700, 300), (1700, 930)] {
        a.resize(w, hh);
        for c in [Cmd::Replace, Cmd::Open, Cmd::PatternHelp, Cmd::GoTo] {
            a.command(&mut h, c);
            a.keys = !a.keys;
            a.dirty();
            a.tick(&mut h);
            a.act(&mut h, Act::Cancel);
        }
    }
}

/// Find in Files over four files, one of them open with a change that isn't saved.
fn found() -> (App, Fake) {
    let (mut a, mut h) = app(&[("a.txt", b"copy_all one\r\ncopy_all two\r\n"), ("b.txt", b"x copy_all")]);
    h.files.insert(format!("{HOME}/old/c.py"), b"copy_logs\n".to_vec());
    h.files.insert(format!("{HOME}/old/d.md"), b"copy_all\n".to_vec());
    typed(&mut a, &mut h, "copy_new "); // (in b.txt)
    a.edit_key(&mut h, CTRL | SHIFT, 0x09);
    a.tap(&mut h, Act::Regex);
    typed(&mut a, &mut h, r"copy_(\w+)");
    typed(&mut a, &mut h, "\tsave_$1\r");
    (a, h)
}

fn disk(h: &Fake) -> Vec<String> {
    h.files.values().map(|v| String::from_utf8_lossy(v).into_owned()).collect()
}

#[test]
fn find_in_files_replaces_and_one_undo_takes_it_back() {
    let (mut a, mut h) = found();
    let before = disk(&h);
    assert_eq!((fact(&a, "found").as_str(), fact(&a, "ticked").as_str()), ("6 matches in 4 files", "6"));
    // Without the file d.md, and without the first line of a.txt.
    a.tap(&mut h, Act::TickFile(3));
    a.tap(&mut h, Act::TickLine(0, 0));
    assert_eq!(fact(&a, "ticked"), "4");
    a.tap(&mut h, Act::ReplaceTicked);
    run(&mut a, &mut h);
    assert_eq!(disk(&h), ["copy_all one\r\nsave_all two\r\n", "x copy_all", "save_logs\n", "copy_all\n"]);
    assert_eq!(text(&mut a), "save_new x save_all"); // (b.txt, still not saved)
    assert!(a.tab().doc.dirty() && !a.tabs[0].doc.dirty());
    assert_eq!((fact(&a, "found").as_str(), fact(&a, "ticked").as_str(), fact(&a, "undo").as_str()), ("2 matches in 2 files", "0", "1"));
    a.edit_key(&mut h, CTRL, 0x1D);
    run(&mut a, &mut h);
    assert_eq!((disk(&h), text(&mut a).as_str()), (before.clone(), "copy_new x copy_all"));
    assert_eq!((fact(&a, "found").as_str(), a.tabs[0].doc.dirty()), ("6 matches in 4 files", false));
    // Again, and back from one of the texts.
    a.command(&mut h, Cmd::Redo);
    run(&mut a, &mut h);
    assert_eq!(h.files[&format!("{HOME}/old/c.py")], b"save_logs\n");
    a.go_tab(0);
    assert_eq!(text(&mut a), "copy_all one\nsave_all two\n");
    a.command(&mut h, Cmd::Undo);
    run(&mut a, &mut h);
    assert_eq!((disk(&h), text(&mut a).as_str()), (before, "copy_all one\ncopy_all two\n"));
}

#[test]
fn files_changed_since_the_search_stay_as_they_are() {
    let (mut a, mut h) = found();
    h.files.insert(format!("{HOME}/old/c.py"), b"copy_logs, longer\n".to_vec());
    a.tap(&mut h, Act::ReplaceTicked);
    run(&mut a, &mut h);
    assert_eq!(disk(&h)[2], "copy_logs, longer\n");
    assert!(a.note.as_ref().unwrap().0.contains("1 file changed since"), "{:?}", a.note);
    // Nor does Undo touch one that was changed after the replace.
    a.go_tab(0);
    typed(&mut a, &mut h, "mine");
    a.command(&mut h, Cmd::Save);
    h.files.insert(format!("{HOME}/old/d.md"), b"other\n".to_vec());
    a.command(&mut h, Cmd::FindInFiles);
    a.command(&mut h, Cmd::Undo);
    run(&mut a, &mut h);
    assert_eq!(disk(&h)[0], "minesave_all one\r\nsave_all two\r\n");
    assert_eq!(disk(&h)[3], "other\n");
}

#[test]
fn a_closed_file_opened_after_the_replace_is_undone_too() {
    let (mut a, mut h) = found();
    a.tap(&mut h, Act::ReplaceTicked);
    run(&mut a, &mut h);
    assert!(a.open(&mut h, &format!("{HOME}/old"), "c.py"));
    assert_eq!(text(&mut a), "save_logs\n");
    a.command(&mut h, Cmd::FindInFiles);
    a.command(&mut h, Cmd::Undo);
    run(&mut a, &mut h);
    a.close_panel();
    assert_eq!((text(&mut a).as_str(), a.tab().doc.dirty(), disk(&h)[2].as_str()), ("copy_logs\n", false, "copy_logs\n"));
}

#[test]
fn a_line_found_opens_where_it_is() {
    let (mut a, mut h) = found();
    a.tap(&mut h, Act::Hit(0, 1));
    assert_eq!((fact(&a, "panel").as_str(), fact(&a, "name").as_str(), a.tab().doc.selected()), ("0", "a.txt", 13..21));
    // What was found is still there; the keys go through it.
    a.command(&mut h, Cmd::FindInFiles);
    a.edit_key(&mut h, 0, 0x52);
    a.key(&mut h, ' ');
    a.key(&mut h, '\u{2193}');
    a.key(&mut h, '\u{2193}');
    a.key(&mut h, '\u{2193}');
    a.tick(&mut h);
    assert_eq!((a.panel.row, fact(&a, "ticked").as_str()), ((2, 0), "5"));
    a.key(&mut h, '\r');
    assert_eq!(fact(&a, "name"), "c.py");
}

#[test]
fn a_changed_pattern_or_folder_needs_a_new_search() {
    let (mut a, mut h) = found();
    let before = disk(&h);
    a.focus = Focus::Find;
    typed(&mut a, &mut h, "x");
    a.tap(&mut h, Act::ReplaceTicked);
    run(&mut a, &mut h);
    assert_eq!(disk(&h), before);
    a.bar.find.set("copy");
    a.new_pattern();
    // Another folder, by the sheet that shows them.
    a.tap(&mut h, Act::Browse);
    assert_eq!(fact(&a, "sheet"), "folder");
    h.files.insert("Stick|USB|Documents/backup/e.txt".into(), b"copy".to_vec());
    a.tap(&mut h, Act::Place(0));
    a.tap(&mut h, Act::Row(0));
    a.tap(&mut h, Act::Yes);
    assert_eq!((a.panel.to.as_str(), fact(&a, "sheet").as_str()), ("Stick|USB|Documents/backup", "none"));
    a.tap(&mut h, Act::Look);
    run(&mut a, &mut h);
    assert_eq!(fact(&a, "found"), "1 match in 1 file");
    // Kinds of files, and Escape: it stops first, then closes.
    a.focus = Focus::Types;
    typed(&mut a, &mut h, "*.py\r");
    assert_eq!(fact(&a, "found"), "No matches");
    a.look(&mut h);
    a.key(&mut h, '\u{1b}');
    assert_eq!((fact(&a, "panel").as_str(), fact(&a, "busy").as_str()), ("1", "0"));
    a.key(&mut h, '\u{1b}');
    assert_eq!(fact(&a, "panel"), "0");
    for (w, hh) in [(1, 1), (200, 60), (700, 300), (1700, 930)] {
        a.resize(w, hh);
        a.command(&mut h, Cmd::FindInFiles);
        a.keys = !a.keys;
        a.dirty();
        a.tick(&mut h);
    }
}

const ALT_SHIFT: u8 = ALT | SHIFT;

#[test]
fn a_block_by_keys_by_pointer_and_by_finger() {
    let lines: String = (0..100).map(|i| format!("item {i}\n")).collect();
    let (mut a, mut h) = app(&[("a.txt", lines.as_bytes())]);
    // The same edit on 100 lines at once, and one undo.
    a.edit_key(&mut h, CTRL, 0x4A);
    (0..99).for_each(|_| a.edit_key(&mut h, ALT_SHIFT, 0x51));
    (0..4).for_each(|_| a.edit_key(&mut h, ALT_SHIFT, 0x4F));
    run(&mut a, &mut h);
    assert_eq!((fact(&a, "block").as_str(), fact(&a, "selected").as_str()), ("100x4", "1"));
    typed(&mut a, &mut h, "part");
    assert_eq!(text(&mut a), lines.replace("item", "part"));
    a.command(&mut h, Cmd::Undo);
    a.command(&mut h, Cmd::Undo);
    assert_eq!((text(&mut a), fact(&a, "dirty").as_str()), (lines.clone(), "0"));
    // By the pointer, past the end of the lines.
    a.key(&mut h, '\u{1b}');
    a.edit_key(&mut h, CTRL, 0x4A);
    a.command(&mut h, Cmd::Column);
    run(&mut a, &mut h);
    let (from, to) = (a.screen_point(5), a.screen_point(12));
    a.down(&mut h, 15, from.0 - 2, from.1, true, false, true);
    a.moved(&mut h, 15, to.0 + 200, to.1 + a.m.row);
    a.up(&mut h, 15, true);
    run(&mut a, &mut h);
    let b = a.tab().doc.block().unwrap();
    assert!(b.from == (0, 5) && b.at.0 == 2 && b.at.1 > 10, "{b:?}");
    // Copied and pasted as a block.
    a.command(&mut h, Cmd::Copy);
    assert_eq!(h.clip, "0\n1\n2");
    a.edit_key(&mut h, CTRL, 0x4A);
    a.command(&mut h, Cmd::Paste);
    assert!(text(&mut a).starts_with("0item 0\n1item 1\n2item 2\nitem 3\n"));
    // Escape ends it. A held finger takes a word; its handle goes on as a block.
    a.key(&mut h, '\u{1b}');
    assert_eq!((fact(&a, "column-mode").as_str(), fact(&a, "block").as_str()), ("0", "none"));
    a.command(&mut h, Cmd::Column);
    run(&mut a, &mut h);
    let (from, to) = (a.screen_point(2), a.screen_point(12));
    a.down(&mut h, 0, from.0, from.1, false, false, false);
    h.now += 600;
    a.tick(&mut h);
    a.moved(&mut h, 0, to.0, to.1);
    a.up(&mut h, 0, false);
    run(&mut a, &mut h);
    assert_eq!(fact(&a, "block").split('x').next(), Some("2"));
    assert!(a.hits.iter().any(|k| k.1 == Act::Handle(false)) && a.hits.iter().any(|k| k.1 == Act::Do(Cmd::Cut)));
    let fixed = a.tab().doc.block().unwrap().at;
    let p = a.hits.iter().find(|k| k.1 == Act::Handle(false)).unwrap().0;
    a.down(&mut h, 0, p.x + p.w / 2, p.y + p.h / 2, false, false, false);
    a.moved(&mut h, 0, p.x + p.w / 2 + 60, p.y + p.h / 2 + a.m.row);
    a.up(&mut h, 0, false);
    assert_eq!(a.tab().doc.block().unwrap().from, fixed);
}

#[test]
fn commands_on_lines_words_and_bookmarks() {
    let (mut a, mut h) = app(&[("a.py", b"b = (1,\n  [2])\na\nb = (1,\n")]);
    a.command(&mut h, Cmd::Doubles);
    assert_eq!(text(&mut a), "b = (1,\n  [2])\na\n");
    a.command(&mut h, Cmd::SortUp);
    assert_eq!(text(&mut a), "  [2])\na\nb = (1,\n");
    a.command(&mut h, Cmd::Undo);
    a.tab().doc.put(4, 4);
    a.edit_key(&mut h, CTRL, 0x10);
    assert_eq!(a.tab().doc.at(), 13);
    a.edit_key(&mut h, CTRL, 0x10);
    assert_eq!(a.tab().doc.at(), 4);
    a.edit_key(&mut h, CTRL, 0x3B);
    a.edit_key(&mut h, CTRL, 0x4D);
    a.edit_key(&mut h, 0, 0x3B);
    assert_eq!((a.tab().doc.at(), fact(&a, "marks").as_str()), (0, "1"));
    a.edit_key(&mut h, CTRL | SHIFT, 0x18);
    assert!(text(&mut a).starts_with("B = "));
    // A tap left of a number.
    let (x, y) = a.screen_point(8);
    let g = a.m.gutter;
    a.down(&mut h, 0, g.x + 10, y, false, false, true);
    a.up(&mut h, 0, true);
    assert!(a.tab().doc.marked(1) && x > g.right());
    // Beside the numbers it still selects the line.
    a.down(&mut h, 0, g.right() - 10, y, false, false, true);
    a.up(&mut h, 0, true);
    assert_eq!(a.tab().doc.selected_text(), "  [2])\n");
}

#[test]
fn split_view() {
    let long: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let (mut a, mut h) = app(&[("a.txt", long.as_bytes()), ("b.txt", b"bee")]);
    a.go_tab(0);
    a.command(&mut h, Cmd::Split);
    run(&mut a, &mut h);
    // The same text twice: each side has its caret and its place.
    a.edit_key(&mut h, CTRL, 0x4D);
    run(&mut a, &mut h);
    let top = a.tab().top;
    assert!(top > 100);
    a.edit_key(&mut h, 0, 0x3F);
    run(&mut a, &mut h);
    assert_eq!((a.tab().top, a.tab().doc.at(), fact(&a, "right").as_str()), (0, 0, "1"));
    // What is typed here moves the other side along with its text.
    typed(&mut a, &mut h, "new\r");
    assert_eq!(a.tab().doc.can_undo(), true);
    a.edit_key(&mut h, 0, 0x3F);
    assert_eq!((a.tab().top, a.tab().doc.at()), (top + 1, long.len() + 4));
    // Another tab on this side; the first stays on the other, as it was there.
    a.go_tab(1);
    run(&mut a, &mut h);
    typed(&mut a, &mut h, "!");
    a.tap(&mut h, Act::Other);
    assert_eq!((a.cur, a.tab().top, fact(&a, "right").as_str()), (0, 0, "1"));
    // (The tap put the caret where it was.)
    assert!(a.tab().doc.at() > 0);
    // The wheel scrolls the side under the pointer and leaves typing where it is.
    let r = a.hits.iter().find(|k| k.1 == Act::Other).unwrap().0;
    a.wheel(&mut h, r.x + 200, r.y + 200, 1, false);
    assert_eq!(a.cur, 0);
    // The tab on the other side closes: both show what is left.
    a.command(&mut h, Cmd::SaveAll);
    a.close_tab(1);
    run(&mut a, &mut h);
    assert_eq!((a.cur, a.other, a.tabs.len()), (0, 0, 1));
    typed(&mut a, &mut h, "x");
    a.edit_key(&mut h, 0, 0x3F);
    run(&mut a, &mut h);
    a.command(&mut h, Cmd::Split);
    run(&mut a, &mut h);
    assert_eq!((fact(&a, "split").as_str(), a.tab().doc.pin), ("0", None));
}

/// Any order of keys and commands: nothing breaks, and undo leads back to the start.
#[test]
fn a_thousand_odd_steps() {
    let start = "fn a() {\n\tlet x = \"{\";\n}\n\nlonger line here, gr\u{fc}n\n";
    for seed in 0..12u32 {
        let (mut a, mut h) = app(&[("a.rs", start.as_bytes()), ("b.txt", b"one\r\ntwo")]);
        let mut s = seed.wrapping_mul(7919) + 3;
        let mut roll = |n: usize| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 8) as usize % n
        };
        for _ in 0..300 {
            match roll(9) {
                0 => a.edit_key(&mut h, ALT_SHIFT, 0x4F + roll(4) as u8),
                1 => a.edit_key(&mut h, roll(4) as u8, [0x4A, 0x4C, 0x4D, 0x4F, 0x50, 0x51, 0x52, 0x2A, 0x3B, 0x3F][roll(10)]),
                2 => a.key(&mut h, ['x', '\r', '\t', ' ', '(', '\u{8}', '\u{1b}'][roll(7)]),
                3 => a.command(&mut h, [Cmd::Column, Cmd::Upper, Cmd::Title, Cmd::SortUp, Cmd::SortDown, Cmd::Doubles, Cmd::Mark, Cmd::Bracket][roll(8)]),
                4 => a.command(&mut h, [Cmd::Split, Cmd::OtherSide, Cmd::Undo, Cmd::Redo, Cmd::Copy, Cmd::Cut, Cmd::Paste, Cmd::Wrap][roll(8)]),
                5 => a.go_tab(roll(2)),
                6 => {
                    let (x, y) = (400 + roll(1200) as i32, 80 + roll(500) as i32);
                    a.down(&mut h, 15, x, y, true, false, true);
                    a.moved(&mut h, 15, x + roll(300) as i32 - 150, y + roll(200) as i32 - 100);
                    a.up(&mut h, 15, true);
                }
                _ => a.tick(&mut h),
            }
            let last = a.tab().doc.lines();
            assert!(a.tab().doc.marks().windows(2).all(|m| m[0] < m[1]) && a.tab().doc.marks().iter().all(|m| *m < last));
        }
        for t in &mut a.tabs {
            while t.doc.can_undo() {
                t.doc.undo(false);
            }
        }
        assert_eq!((a.tabs[0].doc.part(0..start.len()).as_str(), a.tabs[1].doc.bytes().as_slice()), (start, b"one\r\ntwo".as_slice()));
    }
}

#[test]
fn the_desktop_can_end_it_and_open_the_same_files_later() {
    let long = "line\n".repeat(400);
    let (mut a, mut h) = app(&[("a.txt", long.as_bytes()), ("b.txt", b"b")]);
    a.go_tab(0);
    a.tab().doc.go_lines(299, false);
    a.tab().top = 280;
    run(&mut a, &mut h);
    let tabs = |a: &App| a.report().lines().filter_map(|l| l.strip_prefix("tab ").map(String::from)).collect::<Vec<_>>();
    let was = tabs(&a);
    assert_eq!(was, [format!("{HOME}\ta.txt\t280\t299\t1"), format!("{HOME}\tb.txt\t0\t0\t0")]);
    assert_eq!((fact(&a, "loose").as_str(), fact(&a, "dirty").as_str()), ("0", "0"));
    // Again, as main.rs does with what the desktop kept: the tab in front comes once more.
    let mut b = App::new(&mut h, 1200);
    b.resize(W, H);
    for (n, top, line) in [("a.txt", 280, 299), ("b.txt", 0, 0), ("a.txt", 280, 299)] {
        assert!(b.open(&mut h, HOME, n));
        b.back_to(top, line);
    }
    run(&mut b, &mut h);
    assert_eq!(tabs(&b), was);
    // A text in no file: the desktop must know.
    b.command(&mut h, Cmd::New);
    typed(&mut b, &mut h, "x");
    assert_eq!((fact(&b, "loose").as_str(), fact(&b, "dirty").as_str()), ("1", "1"));
}

/// Types on the keys of the screen (`<` Backspace).
fn tapped(a: &mut App, h: &mut Fake, t: &str) {
    for c in t.chars() {
        let up = c.is_ascii_uppercase();
        if up {
            a.tap_key(h, Key::Shift);
        }
        a.tap_key(h, match c {
            '<' => Key::Back,
            '\r' => Key::Enter,
            c => Key::Char(c),
        });
    }
}

#[test]
fn the_screen_keys_suggest_and_correct_words() {
    let (mut a, mut h) = app(&[("letter.txt", b""), ("run.py", b"")]);
    a.go_tab(0);
    typed(&mut a, &mut h, "teh ");
    assert_eq!((text(&mut a).as_str(), fact(&a, "offers").as_str()), ("teh ", ""), "a real keyboard is left alone");
    a.edit_key(&mut h, CTRL, 0x04);
    typed(&mut a, &mut h, "\u{8}");
    a.keys = true;
    run(&mut a, &mut h);
    tapped(&mut a, &mut h, "Teh");
    assert_eq!(fact(&a, "offers").split('|').take(2).collect::<Vec<_>>(), ["Teh", "The"]);
    tapped(&mut a, &mut h, " kernal\rwotk<<<");
    assert_eq!(text(&mut a), "The kernel\nw");
    // One step to undo, and Backspace brings back what was typed.
    tapped(&mut a, &mut h, "rok ");
    assert_eq!(text(&mut a), "The kernel\nwork ");
    a.command(&mut h, Cmd::Undo);
    assert_eq!(text(&mut a), "The kernel\nwrok");
    tapped(&mut a, &mut h, " <");
    assert_eq!(text(&mut a), "The kernel\nwrok ");
    assert!(h.taught.contains(&"1\t\twrok".to_string()), "{:?}", h.taught);
    // A suggestion, then a full stop where its space was.
    tapped(&mut a, &mut h, "tomor");
    let k = fact(&a, "offers").split('|').position(|w| w == "tomorrow").unwrap();
    a.tap_on(&mut h, Act::Offer(k));
    tapped(&mut a, &mut h, "(<<");
    assert_eq!(text(&mut a), "The kernel\nwrok tomorrow");
    // Letters of more than one byte before the word.
    tapped(&mut a, &mut h, " \u{e4}\u{e9} teh ");
    assert_eq!(text(&mut a), "The kernel\nwrok tomorrow \u{e4}\u{e9} the ");
    // Switched off, or in code: nothing.
    h.wants = 0;
    run(&mut a, &mut h);
    tapped(&mut a, &mut h, "teh ");
    assert!(text(&mut a).ends_with("the teh ") && fact(&a, "offers").is_empty());
    h.wants = 7;
    a.go_tab(1);
    a.keys = true;
    run(&mut a, &mut h);
    tapped(&mut a, &mut h, "teh ");
    assert_eq!((text(&mut a).as_str(), fact(&a, "offers").as_str()), ("teh ", ""));
}
