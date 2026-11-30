//! The big numbers, drawn into the framebuffer in four styles: an LCD with
//! seven segments and a point ("8-segment"), a 5x7 dot matrix, nixie tubes
//! and plain stroked figures. Only digits, `:`, `.` and `-` are needed.

use crate::fb::Fb;
use crate::palette::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Segment,
    Pixel,
    Nixie,
    Plain,
}

pub const STYLES: [Style; 4] = [Style::Segment, Style::Pixel, Style::Nixie, Style::Plain];

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Segment => "8-SEGMENT",
            Style::Pixel => "PIXEL",
            Style::Nixie => "NIXIE",
            Style::Plain => "NORMAL",
        }
    }

    pub fn by_name(name: &str) -> Option<Style> {
        STYLES.iter().copied().find(|s| s.name().eq_ignore_ascii_case(name))
    }
}

/// How to draw: the digits' colour (FG, or LOW while a finished timer
/// flashes) and whether unlit segments show faintly.
#[derive(Clone, Copy)]
pub struct Ink {
    pub c: u8,
    pub ghost: bool,
}

type Rect = (i32, i32, i32, i32);
pub type Cell = (f32, f32, f32, f32);
type Pt = (f32, f32);

/// Width of a character in units of the text height.
fn width(style: Style, c: char) -> f32 {
    let narrow = matches!(c, ':' | '.');
    match style {
        Style::Segment => {
            if narrow {
                0.28
            } else {
                0.66
            }
        }
        // Five dots and a gap (one dot and a gap for : and .).
        Style::Pixel => {
            if narrow {
                2.0 / 7.0
            } else {
                6.0 / 7.0
            }
        }
        Style::Nixie => {
            if narrow {
                0.3
            } else {
                0.66
            }
        }
        Style::Plain => {
            if narrow {
                0.3
            } else {
                0.7
            }
        }
    }
}

/// The height `text` is drawn at in a `w` x `h` box.
pub fn size_for(text: &str, style: Style, w: i32, h: i32) -> f32 {
    let units: f32 = text.chars().map(|c| width(style, c)).sum();
    if units <= 0.0 || w <= 0 || h <= 0 {
        return 0.0;
    }
    let size = (h as f32).min(w as f32 / units);
    if style == Style::Pixel {
        // Whole pixels per dot, so every dot is the same size.
        (size / 7.0).floor().max(1.0) * 7.0
    } else {
        size
    }
}

/// Where each character of `text` goes when drawn as large as fits in
/// `rect`, centred: (x, y, width, height) per character.
pub fn cells(text: &str, style: Style, (x, y, w, h): Rect) -> Vec<Cell> {
    let size = size_for(text, style, w, h);
    if size <= 0.0 {
        return vec![];
    }
    let units: f32 = text.chars().map(|c| width(style, c)).sum();
    let mut cx = (x as f32 + (w as f32 - units * size) / 2.0).round();
    let cy = (y as f32 + (h as f32 - size) / 2.0).round();
    text.chars()
        .map(|c| {
            let cw = width(style, c) * size;
            let cell = (cx, cy, cw, size);
            cx += cw;
            cell
        })
        .collect()
}

/// Draw `text` as large as fits in `rect`, centred.
pub fn draw(fb: &mut Fb, rect: Rect, text: &str, style: Style, ink: Ink) {
    for (c, cell) in text.chars().zip(cells(text, style, rect)) {
        match style {
            Style::Segment => segment(fb, cell, c, ink),
            Style::Pixel => pixel(fb, cell, c, ink),
            Style::Nixie => nixie(fb, cell, c, ink),
            Style::Plain => plain(fb, cell, c, ink),
        }
    }
}

// ---------------------------------------------------------------------------
// Seven segments and a point

const A: u8 = 1;
const B: u8 = 2;
const C: u8 = 4;
const D: u8 = 8;
const E: u8 = 16;
const F: u8 = 32;
const G: u8 = 64;

fn segments(c: char) -> Option<u8> {
    Some(match c {
        '0' => A | B | C | D | E | F,
        '1' => B | C,
        '2' => A | B | G | E | D,
        '3' => A | B | G | C | D,
        '4' => F | G | B | C,
        '5' => A | F | G | C | D,
        '6' => A | F | G | E | D | C,
        '7' => A | B | C,
        '8' => 0x7f,
        '9' => A | B | C | D | F | G,
        '-' => G,
        _ => return None,
    })
}

fn segment(fb: &mut Fb, (x, y, w, h): Cell, c: char, ink: Ink) {
    let mid = y + h / 2.0;
    // Lean a little, like a real LCD.
    let skew = |(px, py): Pt| (px + (mid - py) * 0.07, py);
    let cx = x + w / 2.0;
    match c {
        ':' => {
            let r = (h * 0.055).max(1.0);
            for f in [0.32, 0.68] {
                let p = skew((cx, y + h * f));
                fb.capsule(p, p, r, ink.c);
            }
            return;
        }
        '.' => {
            let r = (h * 0.06).max(1.0);
            let p = skew((cx, y + h - r));
            fb.capsule(p, p, r, ink.c);
            return;
        }
        _ => {}
    }
    let Some(mask) = segments(c) else { return };
    let dw = h * 0.5;
    let t = (dw * 0.2).max(2.0);
    let g = (t * 0.18).max(0.6);
    let ht = t / 2.0;
    let left = cx - dw / 2.0 + ht;
    let right = cx + dw / 2.0 - ht;
    let top = y + ht;
    let bottom = y + h - ht;
    let hseg = |x1: f32, x2: f32, yy: f32| [(x1, yy), (x1 + ht, yy - ht), (x2 - ht, yy - ht), (x2, yy), (x2 - ht, yy + ht), (x1 + ht, yy + ht)];
    let vseg = |xx: f32, y1: f32, y2: f32| [(xx, y1), (xx + ht, y1 + ht), (xx + ht, y2 - ht), (xx, y2), (xx - ht, y2 - ht), (xx - ht, y1 + ht)];
    let segs = [
        (A, hseg(left + g, right - g, top)),
        (B, vseg(right, top + g, mid - g)),
        (C, vseg(right, mid + g, bottom - g)),
        (D, hseg(left + g, right - g, bottom)),
        (E, vseg(left, mid + g, bottom - g)),
        (F, vseg(left, top + g, mid - g)),
        (G, hseg(left + g, right - g, mid)),
    ];
    for (bit, pts) in segs {
        let lit = mask & bit != 0;
        if lit || ink.ghost {
            fb.poly(&pts.map(skew), if lit { ink.c } else { GHOST });
        }
    }
}

// ---------------------------------------------------------------------------
// 5x7 dot matrix

const COLON: [&str; 7] = [".", "#", "#", ".", "#", "#", "."];
const POINT: [&str; 7] = [".", ".", ".", ".", ".", ".", "#"];

fn dots(c: char) -> Option<[&'static str; 7]> {
    Some(match c {
        '0' => [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        '1' => ["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."],
        '2' => [".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"],
        '3' => ["#####", "...#.", "..#..", "...#.", "....#", "#...#", ".###."],
        '4' => ["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."],
        '5' => ["#####", "#....", "####.", "....#", "....#", "#...#", ".###."],
        '6' => ["..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###."],
        '7' => ["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."],
        '8' => [".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."],
        '9' => [".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."],
        '-' => [".....", ".....", ".....", "#####", ".....", ".....", "....."],
        ':' => COLON,
        '.' => POINT,
        _ => return None,
    })
}

fn pixel(fb: &mut Fb, (x, y, w, h): Cell, c: char, ink: Ink) {
    let Some(rows) = dots(c) else { return };
    let p = (h / 7.0).round().max(1.0) as i32;
    // A one-pixel gap between dots once they're big enough to spare it.
    let d = if p >= 3 { p - 1 } else { p };
    let cols = rows[0].len() as i32;
    let x0 = (x + (w - (cols * p) as f32) / 2.0).round() as i32;
    let y0 = y.round() as i32;
    for (r, row) in rows.iter().enumerate() {
        for (k, ch) in row.chars().enumerate() {
            let lit = ch == '#';
            if lit || ink.ghost {
                fb.rect(x0 + k as i32 * p, y0 + r as i32 * p, d, d, if lit { ink.c } else { GHOST });
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Stroked figures, shared by the nixie tubes and the plain style.
// Each is a list of polylines in a unit box (x right, y down).

fn arc(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32) -> Vec<Pt> {
    let n = 32;
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

fn bezier(p0: Pt, c: Pt, p1: Pt) -> Vec<Pt> {
    let n = 20;
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            (u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0, u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1)
        })
        .collect()
}

fn strokes(c: char) -> Vec<Vec<Pt>> {
    match c {
        '0' => vec![arc(0.5, 0.5, 0.4, 0.5, 0.0, 360.0)],
        '1' => vec![vec![(0.3, 0.16), (0.54, 0.0), (0.54, 1.0)]],
        '2' => {
            let mut s = arc(0.5, 0.28, 0.38, 0.28, 180.0, 385.0);
            s.extend([(0.1, 1.0), (0.92, 1.0)]);
            vec![s]
        }
        '3' => {
            let mut s = vec![(0.12, 0.0), (0.86, 0.0), (0.42, 0.4)];
            s.extend(arc(0.5, 0.69, 0.38, 0.31, -105.0, 150.0));
            vec![s]
        }
        '4' => vec![vec![(0.7, 1.0), (0.7, 0.0), (0.08, 0.68), (0.94, 0.68)]],
        '5' => {
            let mut s = vec![(0.86, 0.0), (0.22, 0.0), (0.18, 0.47)];
            s.extend(arc(0.5, 0.68, 0.38, 0.32, -140.0, 150.0));
            vec![s]
        }
        '6' => vec![bezier((0.8, 0.02), (0.15, 0.18), (0.17, 0.69)), arc(0.5, 0.69, 0.33, 0.31, 0.0, 360.0)],
        '7' => vec![vec![(0.08, 0.0), (0.92, 0.0), (0.36, 1.0)]],
        '8' => vec![arc(0.5, 0.24, 0.29, 0.24, 0.0, 360.0), arc(0.5, 0.74, 0.35, 0.26, 0.0, 360.0)],
        '9' => vec![arc(0.5, 0.31, 0.33, 0.31, 0.0, 360.0), bezier((0.83, 0.31), (0.85, 0.82), (0.2, 0.98))],
        '-' => vec![vec![(0.15, 0.55), (0.85, 0.55)]],
        _ => vec![],
    }
}

/// Map a figure's unit box onto `(x, y, w, h)` and draw each stroke.
fn stroke_glyph(fb: &mut Fb, c: char, (x, y, w, h): Cell, layers: &[(f32, u8)]) {
    let figure = strokes(c);
    for &(r, col) in layers {
        for s in &figure {
            let pts: Vec<Pt> = s.iter().map(|&(u, v)| (x + u * w, y + v * h)).collect();
            fb.polyline(&pts, r, col);
        }
    }
}

fn dots_for(fb: &mut Fb, (x, y, w, h): Cell, c: char, r: f32, layers: &[(f32, u8)]) {
    let ys: &[f32] = if c == ':' { &[0.36, 0.66] } else { &[0.95] };
    for &f in ys {
        let p = (x + w / 2.0, y + h * f);
        for &(k, col) in layers {
            fb.capsule(p, p, r * k, col);
        }
    }
}

fn nixie(fb: &mut Fb, (x, y, w, h): Cell, c: char, ink: Ink) {
    let wire = (h * 0.022).max(0.7);
    let glow = [(wire * 4.0, GLOW1), (wire * 2.2, GLOW2), (wire, ink.c)];
    if matches!(c, ':' | '.') {
        dots_for(fb, (x, y, w, h), c, (h * 0.04).max(1.0), &[(2.2, GLOW1), (1.0, ink.c)]);
        return;
    }
    // The glass: a round-topped outline.
    let (l, r) = (x + w * 0.07, x + w * 0.93);
    let rad = (r - l) / 2.0;
    let mut glass = vec![(l, y + h - 2.0), (l, y + rad)];
    glass.extend(arc((l + r) / 2.0, y + rad, rad, rad, 180.0, 360.0));
    glass.extend([(r, y + h - 2.0), (l, y + h - 2.0)]);
    fb.polyline(&glass, 0.5, DIM);
    let inner = (x + w * 0.24, y + h * 0.18, w * 0.52, h * 0.7);
    if ink.ghost {
        // The other cathodes, stacked behind the lit one.
        for d in "0123456789".chars().filter(|&d| d != c) {
            stroke_glyph(fb, d, inner, &[(wire * 0.7, GHOST)]);
        }
    }
    stroke_glyph(fb, c, inner, &glow);
}

fn plain(fb: &mut Fb, (x, y, w, h): Cell, c: char, ink: Ink) {
    let r = (h * 0.06).max(1.0);
    if matches!(c, ':' | '.') {
        dots_for(fb, (x, y + r, w, h - 2.0 * r), c, r * 1.3, &[(1.0, ink.c)]);
        return;
    }
    // Inset by the stroke so the outline stays inside the cell.
    let cell = (x + w * 0.1 + r, y + r, w * 0.8 - 2.0 * r, h - 2.0 * r);
    if ink.ghost {
        stroke_glyph(fb, '8', cell, &[(r, GHOST)]);
    }
    stroke_glyph(fb, c, cell, &[(r, ink.c)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_draws_every_character() {
        for style in STYLES {
            for c in "0123456789:.-".chars() {
                let mut fb = Fb::new(60, 60);
                draw(&mut fb, (0, 0, 60, 60), &c.to_string(), style, Ink { c: FG, ghost: false });
                assert!(fb.px.contains(&FG), "{} draws {c:?}", style.name());
            }
        }
    }

    #[test]
    fn styles_have_names() {
        for s in STYLES {
            assert_eq!(Style::by_name(s.name()), Some(s));
        }
    }
}
