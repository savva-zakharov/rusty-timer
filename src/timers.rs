//! Time-keeping state. Clocks store the moment they started, not a count of
//! frames, so every timer keeps running whichever screen is showing.

use std::time::Duration;

/// Monotonic time since an arbitrary point.
///
/// On Android this uses `CLOCK_BOOTTIME`, which (unlike `Instant`) keeps
/// counting while the phone is asleep, so timers stay correct if the screen
/// turns off.
#[cfg(target_os = "android")]
fn now() -> Duration {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `ts` is a valid, writable timespec.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) };
    Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
}

/// The web has no `Instant`: use the browser's clock.
#[cfg(target_arch = "wasm32")]
fn now() -> Duration {
    Duration::from_secs_f64(macroquad::miniquad::date::now())
}

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
fn now() -> Duration {
    static BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    BASE.get_or_init(std::time::Instant::now).elapsed()
}

/// Accumulates running time across start/pause cycles.
#[derive(Clone, Debug, Default)]
pub struct Clock {
    accumulated: Duration,
    started: Option<Duration>,
}

impl Clock {
    pub fn elapsed(&self) -> Duration {
        self.accumulated + self.started.map(|s| now().saturating_sub(s)).unwrap_or_default()
    }
    pub fn is_running(&self) -> bool {
        self.started.is_some()
    }
    pub fn start(&mut self) {
        if self.started.is_none() {
            self.started = Some(now());
        }
    }
    pub fn pause(&mut self) {
        if let Some(s) = self.started.take() {
            self.accumulated += now().saturating_sub(s);
        }
    }
    pub fn toggle(&mut self) {
        if self.is_running() { self.pause() } else { self.start() }
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    /// Set the time shown, running or not (for screenshots).
    pub fn set(&mut self, elapsed: Duration, running: bool) {
        self.accumulated = elapsed;
        self.started = running.then(now);
    }
}

/// A countdown timer. When it reaches zero it keeps counting into overtime.
#[derive(Clone, Debug)]
pub struct Countdown {
    pub duration_secs: u64,
    pub clock: Clock,
    /// Seconds of overtime when the alarm last sounded.
    pub rung: Option<i64>,
}

impl Countdown {
    pub fn new(duration_secs: u64) -> Self {
        Self { duration_secs, clock: Clock::default(), rung: None }
    }

    /// Remaining time in milliseconds; negative once in overtime.
    pub fn remaining_ms(&self) -> i64 {
        self.duration_secs as i64 * 1000 - self.clock.elapsed().as_millis() as i64
    }

    pub fn finished(&self) -> bool {
        self.remaining_ms() <= 0 && self.duration_secs > 0
    }

    /// True when the timer is untouched (shows its full duration).
    pub fn is_idle(&self) -> bool {
        !self.clock.is_running() && self.clock.elapsed().is_zero()
    }

    /// Change the length, kept between 0 and 9:59:59 (the longest the
    /// one hour digit can show).
    pub fn adjust(&mut self, delta_secs: i64) {
        self.duration_secs = (self.duration_secs as i64 + delta_secs).clamp(0, MAX_SECS as i64) as u64;
    }

    /// The length as it's shown while being set: always `HH:MM:SS`, so every
    /// place from hours to seconds has a digit to adjust (the tens hour step is 10 hours,
    /// but it stays zero since the timer can never exceed 9 hours).
    pub fn edit_text(&self) -> String {
        format_hms(self.duration_secs, true)
    }

    /// Text for the big display, e.g. `00:05:00`, `01:05:00`, or `-00:00:00` in overtime.
    pub fn display_text(&self) -> String {
        let rem = self.remaining_ms();
        // Always show hours, so the display is always six digits (00:00:00).
        if rem > 0 {
            // Round up so a freshly started 5:00 timer shows 5:00, not 4:59.
            format_hms((rem as u64).div_ceil(1000), true)
        } else {
            let over = (-rem) as u64 / 1000;
            format!("-{}", format_hms(over, true))
        }
    }
}

pub const MAX_SECS: u64 = 99 * 3600 + 59 * 60 + 59;

/// How many seconds one step of each character of `HH:MM:SS` is worth
/// (None for the colons; the tens hour step is 10 hours).
pub const EDIT_STEPS: [Option<i64>; 8] = [Some(36000), Some(3600), None, Some(600), Some(60), None, Some(10), Some(1)];

pub fn format_hms(total_secs: u64, show_hours: bool) -> String {
    let h = total_secs / 3600;
    let m = (total_secs / 60) % 60;
    let s = total_secs % 60;
    if show_hours || h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Stopwatch display: `MM:SS.cc`, or `H:MM:SS.c` beyond an hour.
pub fn format_stopwatch(d: Duration) -> String {
    let ms = d.as_millis() as u64;
    let cs = (ms / 10) % 100;
    let total = ms / 1000;
    let h = total / 3600;
    let m = (total / 60) % 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{}", cs / 10)
    } else {
        format!("{m:02}:{s:02}.{cs:02}")
    }
}

#[derive(Default)]
pub struct Stopwatch {
    pub clock: Clock,
    /// Lap split times (total elapsed at the moment the lap was taken).
    pub laps: Vec<Duration>,
}

impl Stopwatch {
    pub fn lap(&mut self) {
        if self.clock.is_running() {
            self.laps.push(self.clock.elapsed());
        }
    }
    pub fn reset(&mut self) {
        self.clock.reset();
        self.laps.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(format_hms(300, false), "05:00");
        assert_eq!(format_hms(3661, false), "01:01:01");
        assert_eq!(format_stopwatch(Duration::from_millis(61_234)), "01:01.23");
        assert_eq!(format_stopwatch(Duration::from_millis(3_661_250)), "1:01:01.2");
    }

    #[test]
    fn countdown_display() {
        let t = Countdown::new(300);
        assert_eq!(t.display_text(), "00:05:00");
        assert!(t.is_idle());
        assert_eq!(t.edit_text(), "00:05:00");
        let mut t = Countdown::new(0);
        t.adjust(-10);
        assert_eq!(t.duration_secs, 0);
        t.adjust(100 * 3600);
        assert_eq!(t.edit_text(), "09:59:59");
        assert_eq!(t.edit_text().len(), EDIT_STEPS.len());
    }
}




