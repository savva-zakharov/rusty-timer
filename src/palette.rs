//! Everything on screen is one of a few palette slots, all made from two
//! colours: the foreground (red by default) and the background (black), so
//! the whole interface stays in one hue on an OLED screen in a dark room.

pub type Rgb = [u8; 3];

pub const BG: u8 = 0;
/// Full foreground: digits, key letters, titles, pressed buttons.
pub const FG: u8 = 1;
/// Half bright: labels and button text.
pub const DK: u8 = 2;
/// Dim: grid lines, dashed rules, disabled buttons.
pub const DIM: u8 = 3;
/// Unlit segments, pixels and nixie cathodes.
pub const GHOST: u8 = 4;
/// Nixie glow, outer and inner.
pub const GLOW1: u8 = 5;
pub const GLOW2: u8 = 6;
/// A finished timer's digits on the dark beat of their flash.
pub const LOW: u8 = 7;

pub const SLOTS: usize = 8;

/// How far each slot is from the background towards the foreground.
const MIX: [f32; SLOTS] = [0.0, 1.0, 0.5, 0.22, 0.07, 0.1, 0.3, 0.2];

/// The palette for a foreground, background and brightness (10..=100 %).
/// Brightness dims the foreground only, so the background stays black.
pub fn build(fg: Rgb, bg: Rgb, bright: u8) -> [Rgb; SLOTS] {
    let k = bright.clamp(10, 100) as f32 / 100.0;
    let fg = fg.map(|c| (c as f32 * k).round() as u8);
    MIX.map(|t| mix(bg, fg, t))
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

pub const FG_PRESETS: [(&str, Rgb); 8] = [
    ("RED", [255, 0, 0]),
    ("DEEP RED", [136, 0, 0]),
    ("AMBER", [255, 170, 0]),
    ("ORANGE", [255, 85, 17]),
    ("GREEN", [0, 255, 68]),
    ("CYAN", [0, 221, 255]),
    ("BLUE", [68, 119, 255]),
    ("WHITE", [255, 255, 255]),
];

pub const BG_PRESETS: [(&str, Rgb); 6] = [
    ("BLACK", [0, 0, 0]),
    ("CHARCOAL", [17, 17, 17]),
    ("NAVY", [0, 0, 51]),
    ("MAROON", [34, 0, 0]),
    ("GREY", [85, 85, 85]),
    ("WHITE", [255, 255, 255]),
];

/// The preset's name, or CUSTOM when the colour isn't one.
pub fn name_of(presets: &[(&'static str, Rgb)], rgb: Rgb) -> &'static str {
    presets.iter().find(|p| p.1 == rgb).map_or("CUSTOM", |p| p.0)
}

/// The next (`step` = 1) or previous (-1) preset after `rgb`. A custom colour
/// steps to the first or last preset.
pub fn step_preset(presets: &[(&'static str, Rgb)], rgb: Rgb, step: i32) -> Rgb {
    let n = presets.len() as i32;
    let i = match presets.iter().position(|p| p.1 == rgb) {
        Some(i) => (i as i32 + step).rem_euclid(n),
        None if step > 0 => 0,
        None => n - 1,
    };
    presets[i as usize].1
}

/// One colour channel stepped by 17 (16 levels, 0 to 255).
pub fn step_channel(v: u8, step: i32) -> u8 {
    let level = (v as i32 + 8) / 17;
    ((level + step).clamp(0, 15) * 17) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn red_on_black_by_default() {
        let p = build([255, 0, 0], [0, 0, 0], 100);
        assert_eq!(p[BG as usize], [0, 0, 0]);
        assert_eq!(p[FG as usize], [255, 0, 0]);
        assert!(p.iter().all(|c| c[1] == 0 && c[2] == 0), "every slot is a red");
        assert_eq!(build([255, 0, 0], [0, 0, 0], 50)[FG as usize], [128, 0, 0]);
    }

    #[test]
    fn presets_and_channels_step() {
        assert_eq!(step_preset(&FG_PRESETS, [255, 0, 0], 1), [136, 0, 0]);
        assert_eq!(step_preset(&FG_PRESETS, [255, 0, 0], -1), [255, 255, 255]);
        assert_eq!(step_preset(&FG_PRESETS, [1, 2, 3], 1), [255, 0, 0]);
        assert_eq!(name_of(&FG_PRESETS, [1, 2, 3]), "CUSTOM");
        assert_eq!(step_channel(255, 1), 255);
        assert_eq!(step_channel(0, -1), 0);
        assert_eq!(step_channel(0, 1), 17);
        assert_eq!(step_channel(100, 1), 119);
    }
}
