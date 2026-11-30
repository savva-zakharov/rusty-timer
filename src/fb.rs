//! Palette-indexed framebuffer with a few pixel primitives and text
//! (the same as rusty-sudoku's, plus filled polygons and thick lines for
//! the big digits).

use crate::font;
use crate::palette::*;

pub struct Fb {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
    /// The text style for `text` and friends (set each frame by the app).
    pub font: font::Style,
}

/// Text cell: 6 pixels wide (5x7 glyphs plus a gap), lines 10 apart.
pub const CW: i32 = 6;
pub const LH: i32 = 10;

impl Fb {
    pub fn new(w: i32, h: i32) -> Self {
        Fb { w, h, px: vec![BG; (w * h) as usize], font: font::Style::Standard }
    }

    pub fn clear(&mut self, c: u8) {
        self.px.fill(c);
    }

    #[inline]
    pub fn pset(&mut self, x: i32, y: i32, c: u8) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = c;
        }
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32) -> u8 {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize]
        } else {
            BG
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w);
        let y1 = (y + h).min(self.h);
        for yy in y0..y1 {
            let row = (yy * self.w) as usize;
            self.px[row + x0 as usize..row + x1.max(x0) as usize].fill(c);
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, c: u8) {
        self.rect(x, y, w, 1, c);
    }

    /// 50% checkerboard dither over a rectangle.
    pub fn dither(&mut self, x: i32, y: i32, w: i32, h: i32, c: u8) {
        for yy in y..y + h {
            for xx in x..x + w {
                if (xx + yy) & 1 == 0 {
                    self.pset(xx, yy, c);
                }
            }
        }
    }

    /// Draw `rows` at (x, y): `#` in `ink`, `+` in `alt`, anything else clear.
    /// Each pixel is a `k` x `k` block.
    pub fn sprite_k(&mut self, x: i32, y: i32, rows: &[&str], ink: u8, alt: u8, k: i32) {
        for (j, row) in rows.iter().enumerate() {
            for (i, ch) in row.chars().enumerate() {
                let c = match ch {
                    '#' => ink,
                    '+' => alt,
                    _ => continue,
                };
                self.rect(x + i as i32 * k, y + j as i32 * k, k, k, c);
            }
        }
    }

    /// Convex polygon, filled: pixels whose centres are inside.
    pub fn poly(&mut self, pts: &[(f32, f32)], c: u8) {
        if pts.len() < 3 {
            return;
        }
        let y0 = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32;
        let y1 = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32;
        for y in y0.max(0)..=y1.min(self.h - 1) {
            let cy = y as f32 + 0.5;
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a.1 <= cy && b.1 > cy) || (b.1 <= cy && a.1 > cy) {
                    let x = a.0 + (cy - a.1) / (b.1 - a.1) * (b.0 - a.0);
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            if lo <= hi {
                let x0 = (lo - 0.5).ceil() as i32;
                let x1 = (hi - 0.5).floor() as i32;
                self.rect(x0, y, x1 - x0 + 1, 1, c);
            }
        }
    }

    /// A line `r` pixels either side of (x0, y0)-(x1, y1), with round ends.
    pub fn capsule(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), r: f32, c: u8) {
        let bx0 = (x0.min(x1) - r).floor().max(0.0) as i32;
        let bx1 = (x0.max(x1) + r).ceil().min(self.w as f32 - 1.0) as i32;
        let by0 = (y0.min(y1) - r).floor().max(0.0) as i32;
        let by1 = (y0.max(y1) + r).ceil().min(self.h as f32 - 1.0) as i32;
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let r2 = r * r;
        for y in by0..=by1 {
            let py = y as f32 + 0.5;
            for x in bx0..=bx1 {
                let px = x as f32 + 0.5;
                let t = (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0);
                let (ex, ey) = (px - (x0 + t * dx), py - (y0 + t * dy));
                if ex * ex + ey * ey <= r2 {
                    self.px[(y * self.w + x) as usize] = c;
                }
            }
        }
    }

    /// Thick polyline.
    pub fn polyline(&mut self, pts: &[(f32, f32)], r: f32, c: u8) {
        for p in pts.windows(2) {
            self.capsule(p[0], p[1], r, c);
        }
        if pts.len() == 1 {
            self.capsule(pts[0], pts[0], r, c);
        }
    }

    pub fn text_w(s: &str) -> i32 {
        s.chars().count() as i32 * CW
    }

    pub fn text(&mut self, x: i32, y: i32, s: &str, c: u8) -> i32 {
        let mut cx = x;
        for ch in s.chars() {
            self.glyph(cx, y, ch.to_ascii_uppercase(), c, 1);
            cx += CW;
        }
        cx
    }

    /// One character in the current font, each font pixel `k` x `k`.
    pub fn glyph(&mut self, x: i32, y: i32, ch: char, c: u8, k: i32) {
        let Some(g) = font::styled(ch, self.font) else { return };
        for r in 0..g.h {
            for col in 0..5 {
                if g.on(col, r) {
                    self.rect(x + col as i32 * k, y + (r as i32 + g.top) * k, k, k, c);
                }
            }
        }
    }


    /// A line of box drawing characters (spaces are skipped), each in a full
    /// 6x10 cell: double lines in `major`, single lines in `minor`.
    pub fn boxes(&mut self, x: i32, y: i32, s: &str, major: u8, minor: u8) {
        for (k, ch) in s.chars().enumerate() {
            if let Some(g) = font::boxch(ch) {
                self.sprite_k(x + k as i32 * CW, y, &g, major, minor, 1);
            }
        }
    }

    /// Text where anything inside [brackets] is drawn in the key colour `kc`
    /// and the brackets themselves in `bc`, each font pixel `k` x `k`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_keys(&mut self, x: i32, y: i32, s: &str, c: u8, kc: u8, bc: u8, k: i32) -> i32 {
        let mut cx = x;
        let mut inside = false;
        for ch in s.chars() {
            let col = match ch {
                '[' => {
                    inside = true;
                    bc
                }
                ']' => {
                    inside = false;
                    bc
                }
                _ if inside => kc,
                _ => c,
            };
            self.glyph(cx, y, ch.to_ascii_uppercase(), col, k);
            cx += CW * k;
        }
        cx
    }

    /// Expand palette indices to RGBA using the active palette.
    pub fn write_rgba(&self, out: &mut [u8], pal: &[Rgb; SLOTS]) {
        for (i, &p) in self.px.iter().enumerate() {
            let rgb = pal[p as usize];
            let o = i * 4;
            out[o] = rgb[0];
            out[o + 1] = rgb[1];
            out[o + 2] = rgb[2];
            out[o + 3] = 255;
        }
    }
}
