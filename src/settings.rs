//! Choices kept between sessions, saved as `key=value` lines: colours, the
//! number style, sounds, the screen last shown and the timers' lengths.
//!
//! Desktop: `settings.txt` in the user's config folder (`%APPDATA%\rusty-timer`
//! on Windows, `~/Library/Application Support/rusty-timer` on macOS,
//! `$XDG_CONFIG_HOME` or `~/.config/rusty-timer` elsewhere). Android: the
//! app's files folder. Web: the browser's localStorage (web/settings.js).

use crate::digits;
use crate::font;
use crate::palette::Rgb;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub fg: Rgb,
    pub bg: Rgb,
    /// Foreground brightness, 10 to 100 (%).
    pub bright: u8,
    pub digits: digits::Style,
    /// Unlit segments, dots and cathodes show faintly.
    pub unlit: bool,
    /// A finished timer's digits flash.
    pub flash: bool,
    /// A finished timer beeps.
    pub alarm: bool,
    /// Buttons and the command line click.
    pub clicks: bool,
    pub font: font::Style,
    pub crt: bool,
    /// The screen shown: TIMER, WATCH, TRIPLE or SETUP.
    pub screen: String,
    /// Timer lengths in seconds: the single timer, then the three.
    pub timer: u32,
    pub triple: [u32; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            fg: [255, 0, 0],
            bg: [0, 0, 0],
            bright: 100,
            digits: digits::Style::Segment,
            unlit: false,
            flash: true,
            alarm: true,
            clicks: true,
            font: font::Style::Standard,
            crt: true,
            screen: "TIMER".into(),
            timer: 300,
            triple: [60, 300, 600],
        }
    }
}

fn parse_rgb(v: &str) -> Option<Rgb> {
    let mut it = v.split(',').map(|p| p.trim().parse::<u8>().ok());
    let rgb = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(rgb)
}

impl Settings {
    /// Read saved lines; unknown keys and bad values keep their defaults.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "fg" => s.fg = parse_rgb(v).unwrap_or(s.fg),
                "bg" => s.bg = parse_rgb(v).unwrap_or(s.bg),
                "bright" => s.bright = v.parse::<u8>().map(|b| b.clamp(10, 100)).unwrap_or(s.bright),
                "digits" => s.digits = digits::Style::by_name(v).unwrap_or(s.digits),
                "unlit" => s.unlit = v.parse().unwrap_or(s.unlit),
                "flash" => s.flash = v.parse().unwrap_or(s.flash),
                "alarm" => s.alarm = v.parse().unwrap_or(s.alarm),
                "clicks" => s.clicks = v.parse().unwrap_or(s.clicks),
                "font" => s.font = font::Style::by_name(v).unwrap_or(s.font),
                "crt" => s.crt = v.parse().unwrap_or(s.crt),
                "screen" => s.screen = v.to_string(),
                "timer" => s.timer = v.parse().unwrap_or(s.timer),
                "triple" => {
                    let t: Vec<u32> = v.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                    if let [a, b, c] = t[..] {
                        s.triple = [a, b, c];
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn text(&self) -> String {
        let rgb = |c: Rgb| format!("{},{},{}", c[0], c[1], c[2]);
        let [a, b, c] = self.triple;
        format!(
            "fg={}\nbg={}\nbright={}\ndigits={}\nunlit={}\nflash={}\nalarm={}\nclicks={}\nfont={}\ncrt={}\nscreen={}\ntimer={}\ntriple={a},{b},{c}\n",
            rgb(self.fg),
            rgb(self.bg),
            self.bright,
            self.digits.name(),
            self.unlit,
            self.flash,
            self.alarm,
            self.clicks,
            self.font.name(),
            self.crt,
            self.screen,
            self.timer,
        )
    }
}

/// The saved settings, or defaults when there are none.
pub fn load() -> Settings {
    read().map(|t| Settings::parse(&t)).unwrap_or_default()
}

/// Save the settings (failures are ignored: the timer runs on without them).
pub fn save(s: &Settings) {
    write(&s.text());
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn path() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        env("APPDATA")?
    } else if cfg!(target_os = "macos") {
        env("HOME")?.join("Library/Application Support")
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))?
    };
    Some(dir.join("rusty-timer").join("settings.txt"))
}

#[cfg(target_os = "android")]
fn path() -> Option<std::path::PathBuf> {
    Some("/data/data/io.github.savvazakharov.rusty_timer/files/settings.txt".into())
}

#[cfg(not(target_arch = "wasm32"))]
fn read() -> Option<String> {
    std::fs::read_to_string(path()?).ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn write(text: &str) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&p, text) {
        eprintln!("rusty-timer: couldn't save {}: {e}", p.display());
    }
}

#[cfg(target_arch = "wasm32")]
fn read() -> Option<String> {
    let len = unsafe { js::settings_len() };
    if len < 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    unsafe { js::settings_read(buf.as_mut_ptr()) };
    String::from_utf8(buf).ok()
}

#[cfg(target_arch = "wasm32")]
fn write(text: &str) {
    unsafe { js::settings_write(text.as_ptr(), text.len() as u32) };
}

#[cfg(target_arch = "wasm32")]
mod js {
    extern "C" {
        /// Byte length of the saved settings, or -1 when there are none.
        pub fn settings_len() -> i32;
        /// Copy the saved settings to `dest`.
        pub fn settings_read(dest: *mut u8);
        /// Save `len` bytes of settings text.
        pub fn settings_write(text: *const u8, len: u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        let s = Settings {
            fg: [255, 170, 0],
            bg: [17, 17, 17],
            bright: 40,
            digits: digits::Style::Nixie,
            unlit: true,
            flash: false,
            alarm: false,
            clicks: false,
            font: font::Style::Serif,
            crt: false,
            screen: "TRIPLE".into(),
            timer: 90,
            triple: [1, 2, 3],
        };
        assert_eq!(Settings::parse(&s.text()), s);
    }

    #[test]
    fn red_on_black_is_the_default_and_bad_lines_are_skipped() {
        let s = Settings::parse("fg=1,2\nbright=500\ntriple=1,2\nnonsense\n");
        assert_eq!(s.fg, [255, 0, 0]);
        assert_eq!(s.bg, [0, 0, 0]);
        assert_eq!(s.bright, 100);
        assert_eq!(s.triple, [60, 300, 600]);
    }
}
