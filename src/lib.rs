//! The Text Editor's workings and window contents, without anything that needs Zarus OS:
//! the same code runs in the tests on a PC.
//!
//! - `doc`: one text: letters, caret, undo, encoding and line ends
//! - `find`: plain and regex search, replacements with groups
//! - `infiles`: the search through folders; `panel`: its part of the window
//! - `syntax`: the colours of code, and which bracket belongs to which
//! - `view`: where each letter of the text is on the screen, and drawing it
//! - `ui`: the window: tabs, find bar, side panel, touches, keys
//! - `sheets`: what opens over it: files, questions, pattern help
//! - `keys`: the on-screen keyboard; `suggest`: the words it suggests and corrects
//! - `field`, `canvas`: shared with the rest of Zarus OS and the browser
#![cfg_attr(not(test), no_std)]
extern crate alloc;

#[path = "../shared/apps/browser/src/look.rs"]
pub mod look;
#[path = "../shared/apps/browser/src/canvas.rs"]
pub mod canvas;
pub mod doc;
// The text box every part of Zarus OS uses.
#[path = "../shared/src/field.rs"]
pub mod field;
#[cfg(test)]
mod fake;
pub mod find;
pub mod infiles;
pub mod keys;
pub mod mono;
pub mod panel;
pub mod sheets;
pub mod suggest;
pub mod syntax;
pub mod ui;
pub mod view;
