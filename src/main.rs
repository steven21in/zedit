//! EDITOR.EXE: the Text Editor as a program of its own (its workings and window contents
//! are in lib.rs).
//!
//! It draws the whole inside of its window into a surface that is never shown as a
//! window; the desktop copies the parts it presents (src/progwin.rs) and passes it
//! fingers, keys and menu commands (src/editapp.rs, src/user/edit.rs: LzEdit* calls).
//!
//! Build: cargo build --release   (in this folder), then copy
//! target/x86_64-pc-windows-msvc/release/editor.exe to apps/bin/editor.exe
//! Test:  cargo test --release --lib --target x86_64-unknown-linux-gnu   (or your PC's own)

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../shared/apps/draw/src/heap.rs"]
mod heap;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use editcore::canvas::{self, Rect};
use editcore::look;
use editcore::ui::{App, Cmd, Entry, Host};
use lzapp::calls::*;
use lzapp::event::*;
use lzapp::{PIECE, edit as op};

lzapp::program!();

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetTickCount64() -> u64;
    fn ExitProcess(code: u32) -> !;
}

struct Zarus {
    surface: u64,
    px: *mut u32,
    size: usize,
}

fn host(op: u32, a: u64, b: u64, c: u64) -> u64 {
    // SAFETY: the kernel checks every address it is given.
    unsafe { LzEditHost(op, a, b, c) }
}

fn give(op: u32, t: &str) -> u64 {
    host(op, t.as_ptr() as u64, t.len() as u64, 0)
}

/// The text the kernel has for us.
fn text() -> String {
    let n = host(op::TEXT_LEN, 0, 0, 0) as usize;
    let mut v = vec![0u8; n];
    let mut at = 0;
    while at < n {
        match host(op::TEXT, v[at..].as_mut_ptr() as u64, (n - at) as u64, at as u64) as usize {
            0 => break,
            k => at += k,
        }
    }
    v.truncate(at);
    String::from_utf8(v).unwrap_or_default()
}

/// The answer to a call that ended well or not.
fn told(ok: u64) -> Result<String, String> {
    if ok != 0 { Ok(text()) } else { Err(text()) }
}

impl Host for Zarus {
    fn list(&mut self, to: &str) -> Result<Vec<Entry>, String> {
        Ok(told(give(op::LIST, to))?.lines().filter_map(Entry::from_line).collect())
    }

    fn read(&mut self, to: &str, name: &str, quiet: bool) -> Result<(String, Vec<u8>), String> {
        let n = give(op::OPEN, &format!("{to}\t{name}{}", if quiet { "\tquiet" } else { "" }));
        let place = told(n)?;
        let n = n as usize - 1;
        let mut v = vec![0u8; n];
        let whole = (0..n).step_by(PIECE).all(|at| {
            let len = PIECE.min(n - at);
            host(op::READ, v[at..].as_mut_ptr() as u64, at as u64, len as u64) != 0
        });
        host(op::READ_END, 0, 0, 0);
        if whole { Ok((place, v)) } else { Err(format!("\"{name}\" could not be read to its end.")) }
    }

    fn save(&mut self, to: &str, name: &str, over: bool, data: &[u8], quiet: bool) -> Result<String, String> {
        // (The kernel reads 4 KB here, up to the first zero.)
        let mut what = format!("{}\t{to}\t{name}", over as u8 | (quiet as u8) << 1).into_bytes();
        if what.len() >= 4096 {
            return Err(String::from("The name is too long."));
        }
        what.resize(4096, 0);
        // (All of the file at once: the kernel writes it straight from here.)
        told(host(op::SAVE, what.as_ptr() as u64, data.as_ptr() as u64, data.len() as u64))
    }

    fn walk(&mut self, to: &str) -> Result<Vec<Entry>, String> {
        Ok(told(give(op::WALK, to))?.lines().filter_map(Entry::from_line).collect())
    }

    fn look(&mut self, k: usize) -> Option<usize> {
        (host(op::LOOK, k as u64, 0, 0) as usize).checked_sub(1)
    }

    fn look_read(&mut self, at: usize, out: &mut [u8]) -> bool {
        host(op::LOOK_READ, out.as_mut_ptr() as u64, at as u64, out.len() as u64) != 0
    }

    fn copy(&mut self, t: &str) {
        give(op::COPY, t);
    }

    fn paste(&mut self) -> Option<String> {
        host(op::PASTE, 0, 0, 0);
        Some(text()).filter(|t| !t.is_empty())
    }

    fn keep(&mut self, t: &str) {
        give(op::KEEP, t);
    }

    fn kept(&mut self) -> String {
        let mut v = vec![0u8; 4096];
        let n = host(op::KEPT, v.as_mut_ptr() as u64, v.len() as u64, 0) as usize;
        v.truncate(n);
        String::from_utf8(v).unwrap_or_default()
    }

    fn words(&mut self) -> &'static [u8] {
        // SAFETY: the kernel puts the list there once, its length before it, for as long as
        // we run.
        unsafe {
            let at = LzWords(0, 0, 0) as *const u64;
            if at.is_null() { &[] } else { core::slice::from_raw_parts(at.add(1).cast(), at.read() as usize) }
        }
    }

    fn typing(&mut self) -> u64 {
        // SAFETY: a plain number.
        unsafe { LzWords(1, 0, 0) }
    }

    fn learned(&mut self) -> String {
        let mut v = vec![0u8; 256 << 10];
        // SAFETY: the kernel writes up to that many bytes there.
        let n = unsafe { LzWords(2, v.as_mut_ptr() as u64, v.len() as u64) } as usize;
        v.truncate(n);
        String::from_utf8(v).unwrap_or_default()
    }

    fn learn(&mut self, line: &str) {
        // SAFETY: the kernel reads the line.
        unsafe { LzWords(3, line.as_ptr() as u64, line.len() as u64) };
    }

    fn now(&mut self) -> u64 {
        // SAFETY: no arguments.
        unsafe { GetTickCount64() }
    }

    fn px(&mut self) -> &mut [u32] {
        // SAFETY: our surface stays where it is until we end, and `size` pixels of it are
        // in use (`EV_SIZE`); nothing else in the program touches it.
        unsafe { core::slice::from_raw_parts_mut(self.px, self.size) }
    }

    fn present(&mut self, r: Rect) {
        // SAFETY: the kernel checks the numbers against the surface.
        unsafe { LzEditPresent(self.surface, r.x as u32 as u64 | (r.y as u64) << 32, r.w as u32 as u64 | (r.h as u64) << 32) };
    }
}

fn event(ms: u32) -> Option<Event> {
    let mut e = Event::default();
    // SAFETY: the kernel fills one event.
    (unsafe { LzEditEvent(&mut e, ms) } != 0).then_some(e)
}

#[unsafe(no_mangle)]
pub extern "C" fn start() -> ! {
    // SAFETY: plain system calls; the surface stays mapped until we end.
    unsafe {
        look::set(LzGuiLook() as u32);
        canvas::lend_font(LzGuiFont());
        let screen = LzGuiScreen();
        let (w, h) = (screen as u32, (screen >> 32) as u32);
        let title = [b'E' as u16, 0];
        let id = LzGuiCreate(w, h, title.as_ptr());
        let px = LzGuiBuffer(id);
        if id == 0 || px.is_null() {
            ExitProcess(1);
        }
        run(Zarus { surface: id, px, size: 0 }, w.min(h) as i32)
    }
}

/// `short`: the screen's shorter side.
fn run(mut h: Zarus, short: i32) -> ! {
    let mut app: Option<App> = None;
    let mut told = String::new();
    loop {
        let wait = app.as_ref().map_or(1000, |a| a.wait(h.now()));
        let mut next = event(wait);
        // Everything that came meanwhile, then draw once.
        for _ in 0..64 {
            let Some(e) = next else { break };
            handle(&mut app, &mut h, short, e);
            next = event(0);
        }
        if let Some(e) = next {
            handle(&mut app, &mut h, short, e);
        }
        let Some(a) = app.as_mut() else { continue };
        if a.quit {
            // SAFETY: ends the program.
            unsafe { ExitProcess(0) }
        }
        a.tick(&mut h);
        // What can be done now and what is where, when it changed.
        let now = a.report();
        if now != told {
            give(op::REPORT, &now);
            told = now;
        }
    }
}

fn handle(app: &mut Option<App>, h: &mut Zarus, short: i32, e: Event) {
    if e.kind == EV_LOOK {
        // SAFETY: plain system calls.
        if unsafe { look::set(LzGuiLook() as u32) | canvas::lend_font(LzGuiFont()) } && let Some(a) = app {
            a.redraw();
        }
        return;
    }
    if e.kind == EV_SIZE {
        let (w, hh) = (e.x.max(1), e.y.max(1));
        // SAFETY: our own surface; the kernel refuses sizes that don't fit it.
        if unsafe { LzGuiResize(h.surface, w as u32, hh as u32) } != 0 {
            h.size = w as usize * hh as usize;
            app.get_or_insert_with(|| App::new(h, short)).resize(w, hh);
        }
        return;
    }
    let Some(a) = app else { return };
    match e.kind {
        // (a: a keyboard is there to type on; b: a right click.)
        EV_DOWN => a.down(h, e.slot, e.x, e.y, e.slot == POINTER, e.b != 0, e.a != 0),
        EV_MOVE => a.moved(h, e.slot, e.x, e.y),
        EV_UP => a.up(h, e.slot, e.a != 0),
        // (Bit 16: a shortcut, its code in b's low byte, Ctrl and Shift above.)
        EV_KEY if e.b & 1 << 16 != 0 => a.edit_key(h, (e.b >> 8) as u8, e.b as u8),
        EV_KEY => {
            if let Some(c) = char::from_u32(e.a as u32) {
                a.key(h, c);
            }
        }
        EV_WHEEL => a.wheel(h, e.x, e.y, e.a, e.b != 0),
        EV_COMMAND => {
            if let Some(&c) = Cmd::ALL.get(e.a as usize) {
                a.command(h, c);
            }
        }
        EV_GIVEN => {
            while host(op::GIVEN, 0, 0, 0) != 0 {
                let t = text();
                // (With two lines after them: it was open before.)
                let p: Vec<&str> = t.split('\t').collect();
                match p[..] {
                    [to, name] => {
                        a.open(h, to, name);
                    }
                    [to, name, top, line] => {
                        if a.open(h, to, name) {
                            a.back_to(top.parse().unwrap_or(0), line.parse().unwrap_or(0));
                        }
                    }
                    _ => {}
                }
            }
        }
        EV_CANCEL => a.cancel(),
        EV_CLOSE => a.close(),
        _ => {}
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    give(op::STOPPED, &format!("{info}"));
    // SAFETY: ends the program.
    unsafe { ExitProcess(255) }
}
