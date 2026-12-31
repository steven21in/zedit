//! The letters of the text itself: every one as wide as the others (Noto Sans Mono).

use crate::canvas::{Canvas, mix};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

struct Glyph {
    x: i32,
    y: i32,
    w: usize,
    alpha: Vec<u8>,
}

pub struct Mono {
    face: fontdue::Font,
    made: BTreeMap<(char, u16), Glyph>,
}

impl Default for Mono {
    fn default() -> Self {
        let face = fontdue::Font::from_bytes(include_bytes!("../fonts/mono.ttf") as &[u8], fontdue::FontSettings::default());
        Mono { face: face.expect("our own font file"), made: BTreeMap::new() }
    }
}

impl Mono {
    /// How wide a letter is.
    pub fn cell(&self, size: i32) -> f32 {
        self.face.metrics('0', size as f32).advance_width
    }

    /// `ch` with its cell's left edge at `x`, on the line whose letters stand on `base`.
    pub fn put(&mut self, c: &mut Canvas, x: i32, base: i32, ch: char, size: i32, ink: u32) {
        if ch == ' ' {
            return;
        }
        let face = &self.face;
        let g = self.made.entry((ch, size as u16)).or_insert_with(|| {
            // What the font doesn't have, and control letters, show as a box with a sign.
            let ch = if face.lookup_glyph_index(ch) == 0 || ch.is_control() { '\u{FFFD}' } else { ch };
            let (m, alpha) = face.rasterize(ch, size as f32);
            Glyph { x: m.xmin, y: -(m.height as i32) - m.ymin, w: m.width, alpha }
        });
        if g.w == 0 {
            return;
        }
        let (gx, gy) = (x + g.x, base + g.y);
        let ink = crate::look::pen(ink, c.under(gx, gy));
        for (j, row) in g.alpha.chunks_exact(g.w).enumerate() {
            let py = gy + j as i32;
            if py < c.clip.y || py >= c.clip.bottom() {
                continue;
            }
            for (i, &a) in row.iter().enumerate() {
                let px = gx + i as i32;
                if a != 0 && px >= c.clip.x && px < c.clip.right() {
                    let p = &mut c.px[(py * c.w + px) as usize];
                    *p = mix(*p, ink, a as u32 + (a >> 7) as u32);
                }
            }
        }
    }
}
