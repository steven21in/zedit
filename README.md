# Text Editor

The text editor of Zarus OS, a from-scratch operating system in Rust for the Microsoft Surface
Go (1st generation).

![Find and replace with a pattern, showing the result before replacing](docs/editor.png)

- **Find and replace** with plain text or patterns (regex), and the result shown before you replace
- **Find in Files:** through a folder and the folders in it
- **Tabs** and a split window, with a list of the open files at the side
- **Colours for code:** Rust, Python, Java, Kotlin, C, C++, C#, JavaScript, Go and others
- **Encodings:** reads and writes UTF-8 and UTF-16, and keeps a file's line ends
- **Touch:** an on-screen keyboard that suggests and corrects words

## What you can do with it

**The Text Editor runs only on Zarus OS.** It is a Windows program file without Windows: it gets
its window, touches and files from calls that only Zarus OS has (`LzGui...`, `LzEdit...`, listed
in `shared/apps/lzapp/src/calls.rs`).
On any PC you can build it and run its tests, which cover everything but `src/main.rs`.

    cargo build --release                                         # target/x86_64-pc-windows-msvc/release/editor.exe
    cargo test --release --lib --target x86_64-unknown-linux-gnu  # on Linux

You need [rustup](https://rustup.rs), which fetches the right Rust by itself. No Visual Studio.

## Where things are

| | |
|---|---|
| `src/lib.rs` | the list of the parts, with a line on each |
| `src/doc.rs`, `src/doc/` | one text: letters, caret, undo, encoding and line ends |
| `src/find.rs`, `src/infiles.rs` | search and replace, in one text and through folders |
| `src/syntax.rs` | the colours of code, with the list of languages |
| `src/ui.rs`, `src/view.rs` | the window: layout, touches, keys, drawing the text |
| `src/main.rs` | the calls to Zarus OS; `trait Host` in `src/ui.rs` is what a port to another system has to provide |
| `shared/apps/words/` | word suggestions and corrections |
| `shared/apps/lzapp/` | what Zarus OS and its apps agree on: calls, events, numbers and their version |
| `shared/` | files of other parts of the system that the editor uses |

Paths in comments such as `src/editapp.rs` or `apps/bin` mean the system's own repository.

## Licence

Apache License 2.0, see [LICENSE](LICENSE). Fonts and libraries have licences of their own, see
[NOTICE](NOTICE).
