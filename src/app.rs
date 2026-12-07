//! The app: the four screens, input, the portrait and landscape layouts and
//! drawing, in rusty-sudoku's style (HUD, dashed rules, box drawing frames,
//! a typed command line and a bar of [K]EY buttons along the bottom).

use crate::digits::{self, Ink};
use crate::fb::{Fb, CW, LH};
use crate::font::STYLES as FONTS;
use crate::palette::*;
use crate::settings::Settings;
use crate::timers::{format_hms, format_stopwatch, Countdown, Stopwatch, EDIT_STEPS};
use macroquad::audio::{play_sound, PlaySoundParams, Sound};
use macroquad::input::{is_key_pressed, is_mouse_button_down, is_mouse_button_pressed, KeyCode, MouseButton};
use std::collections::VecDeque;
use std::time::Duration;

/// Base screen: 315 x 560 in portrait, 560 x 315 in landscape (16:9).
pub const LONG: i32 = 560;
pub const SHORT: i32 = 315;

/// The framebuffer size for a window: the base screen for its orientation,
/// grown along whichever side the window has extra room on.
pub fn screen_size(sw: f32, sh: f32) -> (i32, i32) {
    let (bw, bh) = if sw >= sh { (LONG, SHORT) } else { (SHORT, LONG) };
    if sw <= 0.0 || sh <= 0.0 {
        return (bw, bh);
    }
    if sw / sh >= bw as f32 / bh as f32 {
        (((bh as f32 * sw / sh).round() as i32).clamp(bw, 3 * bw), bh)
    } else {
        (bw, ((bw as f32 * sh / sw).round() as i32).clamp(bh, 3 * bh))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Timer,
    Watch,
    Triple,
    Setup,
}

/// The bar along the bottom: one button per screen.
const SCREENS: [(Screen, &str); 4] =
    [(Screen::Timer, "[1]TIMER"), (Screen::Watch, "[2]WATCH"), (Screen::Triple, "[3]TRIPLE"), (Screen::Setup, "[4]SETUP")];

impl Screen {
    pub fn name(self) -> &'static str {
        match self {
            Screen::Timer => "TIMER",
            Screen::Watch => "WATCH",
            Screen::Triple => "TRIPLE",
            Screen::Setup => "SETUP",
        }
    }

    pub fn by_name(name: &str) -> Option<Screen> {
        SCREENS.iter().map(|s| s.0).find(|s| s.name().eq_ignore_ascii_case(name))
    }
}

/// Which countdown: the single timer or one of the three.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    Main,
    Tri(usize),
}

/// The settings screen's rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Opt {
    Digits,
    Unlit,
    Flash,
    Alarm,
    Clicks,
    Font,
    Crt,
    Bright,
    Fg,
    FgR,
    FgG,
    FgB,
    Bg,
    BgR,
    BgG,
    BgB,
}

const DISPLAY_OPTS: [(Opt, &str); 8] = [
    (Opt::Digits, "NUMBERS"),
    (Opt::Unlit, "UNLIT"),
    (Opt::Flash, "FLASH"),
    (Opt::Alarm, "ALARM"),
    (Opt::Clicks, "CLICKS"),
    (Opt::Font, "FONT"),
    (Opt::Crt, "CRT"),
    (Opt::Bright, "BRIGHT"),
];

const COLOUR_OPTS: [(Opt, &str); 8] = [
    (Opt::Fg, "COLOUR"),
    (Opt::FgR, "  R"),
    (Opt::FgG, "  G"),
    (Opt::FgB, "  B"),
    (Opt::Bg, "BACK"),
    (Opt::BgR, "  R"),
    (Opt::BgG, "  G"),
    (Opt::BgB, "  B"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Screen(Screen),
    /// Start, stop or resume a countdown.
    Toggle(Which),
    Reset(Which),
    Preset(Which, u32),
    /// An arrow above or below a digit: add (or take) that digit's step.
    Adjust(Which, i32),
    /// Pressing on a digit: dragging up or down from there adds or takes
    /// that digit's step (seconds) once per few pixels moved.
    Spin(Which, i32),
    /// Open the SET dialog for one of the three timers.
    Edit(usize),
    Done,
    WatchToggle,
    Lap,
    WatchReset,
    /// Step a setting back (-1) or forward (+1).
    Opt(Opt, i32),
    Defaults,
    Quit,
}

/// Lengths offered for a countdown, four to a row. Finer changes are made
/// on the digits themselves.
const PRESETS: [(&str, u32); 8] =
    [("1M", 60), ("2M", 120), ("3M", 180), ("5M", 300), ("10M", 600), ("15M", 900), ("30M", 1800), ("1H", 3600)];

/// Pixels of drag per step when spinning a digit.
const SPIN_PX: f32 = 32.0;

/// A digit being dragged: which countdown, the digit's step in seconds, where
/// the drag started (framebuffer y) and how many steps it has made so far.
#[derive(Clone, Copy, Debug)]
struct Spin {
    which: Which,
    step: i32,
    y0: f32,
    done: i32,
}

type Rect = (i32, i32, i32, i32);

fn in_rect(mx: i32, my: i32, (x, y, w, h): Rect) -> bool {
    mx >= x && mx < x + w && my >= y && my < y + h
}

/// Width in pixels of text at `k` times the font size.
fn text_w(s: &str, k: i32) -> i32 {
    Fb::text_w(s) * k - k
}

/// x that centres `s` (at scale `k`) in a span starting at `x` of width `w`.
fn centred(x: i32, w: i32, s: &str, k: i32) -> i32 {
    x + (w - text_w(s, k)) / 2
}

/// A button: its label (may be empty: a bare hit area), where the label is
/// drawn and at what scale, and the (generous) area that takes the tap.
#[derive(Clone)]
struct Button {
    action: Action,
    hit: Rect,
    label: String,
    x: i32,
    y: i32,
    k: i32,
    /// Label colour when idle.
    normal: u8,
    /// Shown lit (inverse video), e.g. the screen being shown.
    on: bool,
    /// Takes taps (false: greyed out, or behind a dialog).
    live: bool,
    /// What lights up when hovered or pressed: a grid cell, or (None) the
    /// box round the label.
    fill: Option<Rect>,
}

impl Button {
    fn new(action: Action, hit: Rect, label: impl Into<String>, k: i32) -> Button {
        let label = label.into();
        let (hx, hy, hw, hh) = hit;
        let x = centred(hx, hw, &label, k);
        let y = hy + (hh - 7 * k) / 2;
        Button { action, hit, label, x, y, k, normal: DK, on: false, live: true, fill: None }
    }

    fn label_box(&self) -> Rect {
        (self.x - 2 * self.k, self.y - 2 * self.k, text_w(&self.label, self.k) + 4 * self.k, 11 * self.k)
    }
}

enum El {
    /// Text at (x, y) in a colour, at a scale, [keys] lit.
    Text(i32, i32, String, u8, i32),
    /// A line of box drawing characters: double lines in DK, single in DIM.
    Boxes(i32, i32, String),
    Dashed(i32, i32, i32),
    /// A dashed upright line at x, from y0 to y1.
    VDashed(i32, i32, i32),
    Rect(Rect, u8),
    Digits(Rect, String, Ink),
    /// A triangle pointing up (true) or down, centred in the rectangle, and
    /// the button it belongs to (it lights up with it).
    Arrow(Rect, bool, Action),
}

/// A screen as drawn: its parts and buttons. With a dialog open, the parts
/// and buttons from `dialog` on are the dialog's, drawn over the rest.
#[derive(Default)]
struct View {
    els: Vec<El>,
    buttons: Vec<Button>,
    dialog: Option<(usize, usize)>,
}

impl View {
    fn text(&mut self, x: i32, y: i32, s: impl Into<String>, c: u8) {
        self.els.push(El::Text(x, y, s.into(), c, 1));
    }

    fn boxes(&mut self, x: i32, y: i32, lines: Vec<String>) {
        for (n, line) in lines.into_iter().enumerate() {
            self.els.push(El::Boxes(x, y + n as i32 * LH, line));
        }
    }
}

/// Box drawing lines for a grid of `cols` x `rows` cells, each `cw`
/// characters by `ch` lines inside: double lines round the edge, single
/// lines between, as rusty-sudoku's number pads.
fn grid_lines(cols: usize, rows: usize, cw: usize, ch: usize) -> Vec<String> {
    let row = |l: &str, fill: &str, mid: &str, r: &str| {
        let cells: Vec<String> = (0..cols).map(|_| fill.repeat(cw)).collect();
        format!("{l}{}{r}", cells.join(mid))
    };
    let mut out = vec![row("╔", "═", "╤", "╗")];
    for r in 0..rows {
        for _ in 0..ch {
            out.push(row("║", " ", "│", "║"));
        }
        out.push(if r + 1 == rows { row("╚", "═", "╧", "╝") } else { row("╟", "─", "┼", "╢") });
    }
    out
}

/// Characters per cell for a grid of `cols` cells across `w` pixels.
fn cell_chars(w: i32, cols: usize) -> usize {
    ((w / CW - 1).max(0) as usize / cols).saturating_sub(1).max(1)
}

fn grid_w(cols: usize, cw: usize) -> i32 {
    (cols * (cw + 1) + 1) as i32 * CW
}

fn grid_h(rows: usize, ch: usize) -> i32 {
    (rows * (ch + 1) + 1) as i32 * LH
}

/// A grid of buttons at (x, y), `cols` across, each cell `cw` x `ch`
/// characters, labels at scale `k`. Returns the grid's height in pixels.
fn grid(v: &mut View, (x, y): (i32, i32), cols: usize, (cw, ch): (usize, usize), items: Vec<(String, Action)>, k: i32, live: bool) -> i32 {
    let rows = items.len().div_ceil(cols);
    v.boxes(x, y, grid_lines(cols, rows, cw, ch));
    let (px, py) = ((cw as i32 + 1) * CW, (ch as i32 + 1) * LH);
    for (n, (label, action)) in items.into_iter().enumerate() {
        let (c, r) = ((n % cols) as i32, (n / cols) as i32);
        // The cell inside its lines: single lines run at x = 2 / y = 4 of
        // their character cells, double ones at 1, 3 / 3, 5.
        let cell = (x + c * px + 4, y + r * py + 6, px - 3, py - 1);
        let mut b = Button::new(action, cell, label, k);
        b.fill = Some(cell);
        b.normal = FG;
        b.live = live;
        v.buttons.push(b);
    }
    grid_h(rows, ch)
}

/// Draw a button: plain, hovered (dim box), or pressed / on (inverse video).
fn draw_button(fb: &mut Fb, b: &Button, hover: bool, pressed: bool) {
    let (ax, ay, aw, ah) = b.fill.unwrap_or_else(|| b.label_box());
    if b.label.is_empty() {
        if b.live && (hover || pressed) {
            fb.dither(ax, ay, aw, ah, if pressed { DK } else { DIM });
        }
        return;
    }
    if !b.live {
        fb.text_keys(b.x, b.y, &b.label, DIM, DIM, DIM, b.k);
    } else if b.on || pressed {
        fb.rect(ax, ay, aw, ah, FG);
        fb.text_keys(b.x, b.y, &b.label, BG, BG, BG, b.k);
    } else if hover {
        fb.rect(ax, ay, aw, ah, DIM);
        fb.text_keys(b.x, b.y, &b.label, FG, FG, DK, b.k);
    } else {
        fb.text_keys(b.x, b.y, &b.label, b.normal, FG, DIM, b.k);
    }
}

fn dashed(fb: &mut Fb, y: i32, x0: i32, x1: i32) {
    let mut x = x0;
    while x < x1 {
        fb.hline(x, y, 4.min(x1 - x), DIM);
        x += 6;
    }
}

fn version() -> String {
    let v = env!("CARGO_PKG_VERSION");
    format!("V{}", v.strip_suffix(".0").unwrap_or(v))
}

fn on_off(b: bool) -> &'static str {
    if b {
        "ON"
    } else {
        "OFF"
    }
}

#[derive(Default)]
pub struct Sounds {
    pub clicks: Vec<Sound>,
    pub enters: Vec<Sound>,
    pub escapes: Vec<Sound>,
    pub alarm: Option<Sound>,
}

/// Typing speed of the command line, in characters per second.
const TYPE_CPS: f32 = 70.0;
const VOLUME: f32 = 0.3;
const ALARM_VOLUME: f32 = 0.7;
/// The alarm repeats every few seconds for the first minute of overtime.
const ALARM_EVERY: i64 = 3;
const ALARM_FOR: i64 = 60;

const DIALOG_W: i32 = 252;

pub struct App {
    pub set: Settings,
    pub screen: Screen,
    pub sounds: Sounds,
    pub timer: Countdown,
    pub watch: Stopwatch,
    pub tri: [Countdown; 3],
    /// The three-timer SET dialog, open for one of them.
    pub dialog: Option<usize>,
    w: i32,
    h: i32,
    t: f32,
    hover: Option<Action>,
    /// The button just pressed and how much longer it shows lit.
    flash: Option<(Action, f32)>,
    msg: String,
    typed: f32,
    queue: VecDeque<String>,
    click_n: usize,
    /// A digit being dragged up or down.
    spin: Option<Spin>,
}

impl App {
    pub fn new(set: Settings) -> App {
        let screen = Screen::by_name(&set.screen).unwrap_or(Screen::Timer);
        let screen = if screen == Screen::Setup { Screen::Timer } else { screen };
        App {
            timer: Countdown::new(set.timer as u64),
            tri: set.triple.map(|s| Countdown::new(s as u64)),
            set,
            screen,
            sounds: Sounds::default(),
            watch: Stopwatch::default(),
            dialog: None,
            w: SHORT,
            h: LONG,
            t: 0.0,
            hover: None,
            flash: None,
            msg: String::new(),
            typed: 0.0,
            queue: VecDeque::new(),
            click_n: 0,
            spin: None,
        }
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
    }

    pub fn palette(&self) -> [Rgb; SLOTS] {
        build(self.set.fg, self.set.bg, self.set.bright)
    }

    /// The settings to save: the choices, the screen and the timers' lengths.
    pub fn settings(&self) -> Settings {
        let mut s = self.set.clone();
        s.screen = self.screen.name().into();
        s.timer = self.timer.duration_secs as u32;
        s.triple = [0, 1, 2].map(|i| self.tri[i].duration_secs as u32);
        s
    }

    fn countdown(&mut self, w: Which) -> &mut Countdown {
        match w {
            Which::Main => &mut self.timer,
            Which::Tri(i) => &mut self.tri[i],
        }
    }

    fn countdown_name(w: Which) -> String {
        match w {
            Which::Main => "TIMER".into(),
            Which::Tri(i) => format!("TIMER {}", i + 1),
        }
    }

    fn running(&self, s: Screen) -> bool {
        match s {
            Screen::Timer => self.timer.clock.is_running(),
            Screen::Watch => self.watch.clock.is_running(),
            Screen::Triple => self.tri.iter().any(|t| t.clock.is_running()),
            Screen::Setup => false,
        }
    }

    // ------------------------------------------------------------------
    // Messages and sounds

    /// Type a message on the command line (after the one being typed).
    pub fn say(&mut self, s: impl Into<String>) {
        let s = s.into();
        if self.typed < self.msg.chars().count() as f32 {
            if self.queue.len() >= 2 {
                self.queue.pop_front();
            }
            self.queue.push_back(s);
        } else {
            self.msg = s;
            self.typed = 0.0;
        }
    }

    /// Show the message whole at once (screenshots).
    pub fn finish_typing(&mut self) {
        self.typed = self.msg.chars().count() as f32;
    }

    fn step_messages(&mut self, dt: f32) {
        let len = self.msg.chars().count() as f32;
        if self.typed < len {
            let before = self.typed as usize;
            self.typed = (self.typed + dt * TYPE_CPS).min(len);
            // A click every other character.
            if self.typed as usize / 2 != before / 2 {
                self.play(|s| &s.clicks);
            }
        } else if let Some(next) = self.queue.pop_front() {
            self.msg = next;
            self.typed = 0.0;
        }
    }

    fn play(&mut self, which: fn(&Sounds) -> &Vec<Sound>) {
        if !self.set.clicks {
            return;
        }
        let pool = which(&self.sounds);
        if pool.is_empty() {
            return;
        }
        self.click_n = self.click_n.wrapping_add(1);
        play_sound(&pool[self.click_n % pool.len()], PlaySoundParams { looped: false, volume: VOLUME });
    }

    /// Sound the alarm for finished countdowns: when one first runs out,
    /// then every few seconds for the first minute of overtime.
    fn ring_alarms(&mut self) {
        let mut done = vec![];
        let mut ring = false;
        let [t0, t1, t2] = &mut self.tri;
        let all = [(Which::Main, &mut self.timer), (Which::Tri(0), t0), (Which::Tri(1), t1), (Which::Tri(2), t2)];
        for (which, c) in all {
            if !c.clock.is_running() || !c.finished() {
                continue;
            }
            let over = -c.remaining_ms() / 1000;
            match c.rung {
                None => {
                    done.push(which);
                    ring = true;
                    c.rung = Some(over);
                }
                Some(r) if over < ALARM_FOR && over >= r + ALARM_EVERY => {
                    ring = true;
                    c.rung = Some(over);
                }
                _ => {}
            }
        }
        for which in done {
            self.say(format!("{} DONE", Self::countdown_name(which)));
        }
        if ring && self.set.alarm {
            if let Some(a) = &self.sounds.alarm {
                play_sound(a, PlaySoundParams { looped: false, volume: ALARM_VOLUME });
            }
        }
    }

    // ------------------------------------------------------------------
    // Input

    /// One frame: messages, alarms, taps and keys. False to quit.
    pub fn update(&mut self, dt: f32, mouse: (f32, f32)) -> bool {
        self.t += dt;
        self.step_messages(dt);
        if let Some(f) = &mut self.flash {
            f.1 -= dt;
        }
        self.flash = self.flash.filter(|f| f.1 > 0.0);
        self.ring_alarms();

        let (mx, my) = (mouse.0.floor() as i32, mouse.1.floor() as i32);
        let view = self.view();
        self.hover = view.buttons.iter().rev().find(|b| b.live && in_rect(mx, my, b.hit)).map(|b| b.action);
        let mut actions = vec![];
        // Touches arrive as the mouse too.
        if is_mouse_button_pressed(MouseButton::Left) {
            match self.hover {
                // Pressing on a digit starts a drag rather than a tap.
                Some(Action::Spin(which, step)) => self.spin = Some(Spin { which, step, y0: mouse.1, done: 0 }),
                Some(a) => {
                    actions.push(a);
                    self.flash = Some((a, 0.15));
                }
                None => {}
            }
        }
        if is_mouse_button_down(MouseButton::Left) {
            self.spin_to(mouse.1);
        } else {
            self.spin = None;
        }
        actions.extend(self.keys());
        for a in actions {
            if !self.run(a) {
                return false;
            }
        }
        true
    }

    /// Follow a digit being dragged to `y`: one step up for every few pixels
    /// above where it started, one down for every few below.
    fn spin_to(&mut self, y: f32) {
        let Some(mut s) = self.spin else { return };
        let steps = ((s.y0 - y) / SPIN_PX).trunc() as i32;
        if steps != s.done {
            let c = self.countdown(s.which);
            if c.is_idle() {
                c.adjust(((steps - s.done) * s.step) as i64);
                self.play(|s| &s.clicks);
            }
            s.done = steps;
            self.spin = Some(s);
        }
    }

    fn keys(&self) -> Vec<Action> {
        use KeyCode::*;
        let mut out = vec![];
        let pressed = |k: KeyCode| is_key_pressed(k);
        if let Some(i) = self.dialog {
            if pressed(Escape) || pressed(Enter) || pressed(D) {
                out.push(Action::Done);
            }
            if pressed(S) || pressed(Space) {
                out.push(Action::Toggle(Which::Tri(i)));
            }
            return out;
        }
        for (k, s) in [(Key1, Screen::Timer), (Key2, Screen::Watch), (Key3, Screen::Triple), (Key4, Screen::Setup)] {
            if pressed(k) {
                out.push(Action::Screen(s));
            }
        }
        if pressed(Tab) {
            let n = SCREENS.iter().position(|s| s.0 == self.screen).unwrap_or(0);
            out.push(Action::Screen(SCREENS[(n + 1) % SCREENS.len()].0));
        }
        match self.screen {
            Screen::Timer => {
                if pressed(S) || pressed(Space) {
                    out.push(Action::Toggle(Which::Main));
                }
                if pressed(R) {
                    out.push(Action::Reset(Which::Main));
                }
            }
            Screen::Watch => {
                if pressed(S) || pressed(Space) {
                    out.push(Action::WatchToggle);
                }
                if pressed(L) {
                    out.push(Action::Lap);
                }
                if pressed(R) {
                    out.push(Action::WatchReset);
                }
            }
            Screen::Triple => {
                // Q, W and E start or stop the three timers.
                for (k, i) in [(Q, 0), (W, 1), (E, 2)] {
                    if pressed(k) {
                        out.push(Action::Toggle(Which::Tri(i)));
                    }
                }
            }
            Screen::Setup => {
                if pressed(D) {
                    out.push(Action::Defaults);
                }
            }
        }
        if pressed(Escape) {
            out.push(Action::Quit);
        }
        out
    }

    fn run(&mut self, a: Action) -> bool {
        match a {
            Action::Screen(s) => {
                if self.screen != s {
                    self.screen = s;
                    self.play(|s| &s.clicks);
                }
            }
            Action::Toggle(w) => {
                let name = Self::countdown_name(w);
                let c = self.countdown(w);
                if c.is_idle() && c.duration_secs == 0 {
                    self.say("SET A TIME FIRST");
                    return true;
                }
                let was_idle = c.is_idle();
                c.clock.toggle();
                let running = c.clock.is_running();
                let msg = if running {
                    let verb = if was_idle { "STARTED" } else { "RESUMED" };
                    format!("{name} {verb} {}", format_hms(c.duration_secs, true))
                } else {
                    format!("{name} STOPPED AT {}", c.display_text())
                };
                self.say(msg);
                if running {
                    self.play(|s| &s.enters);
                } else {
                    self.play(|s| &s.escapes);
                }
            }
            Action::Reset(w) => {
                let name = Self::countdown_name(w);
                let c = self.countdown(w);
                c.clock.reset();
                c.rung = None;
                let len = format_hms(c.duration_secs, true);
                self.say(format!("{name} RESET TO {len}"));
                self.play(|s| &s.escapes);
            }
            Action::Preset(w, secs) => {
                self.countdown(w).duration_secs = secs as u64;
                self.play(|s| &s.clicks);
            }
            Action::Adjust(w, d) => {
                let c = self.countdown(w);
                if c.is_idle() {
                    c.adjust(d as i64);
                    self.play(|s| &s.clicks);
                }
            }
            // Drags are followed in `update`.
            Action::Spin(..) => {}
            Action::Edit(i) => {
                self.dialog = Some(i);
                self.play(|s| &s.enters);
            }
            Action::Done => {
                if let Some(i) = self.dialog.take() {
                    let len = format_hms(self.tri[i].duration_secs, true);
                    self.say(format!("TIMER {} SET TO {len}", i + 1));
                }
                self.play(|s| &s.escapes);
            }
            Action::WatchToggle => {
                let was_zero = self.watch.clock.elapsed().is_zero();
                self.watch.clock.toggle();
                if self.watch.clock.is_running() {
                    self.say(if was_zero { "WATCH STARTED" } else { "WATCH RESUMED" });
                    self.play(|s| &s.enters);
                } else {
                    let at = format_stopwatch(self.watch.clock.elapsed());
                    self.say(format!("WATCH STOPPED AT {at}"));
                    self.play(|s| &s.escapes);
                }
            }
            Action::Lap => {
                if self.watch.clock.is_running() {
                    self.watch.lap();
                    let n = self.watch.laps.len();
                    let split = self.watch.laps[n - 1] - if n > 1 { self.watch.laps[n - 2] } else { Duration::ZERO };
                    self.say(format!("LAP {n} {}", format_stopwatch(split)));
                    self.play(|s| &s.clicks);
                }
            }
            Action::WatchReset => {
                if !self.watch.clock.is_running() {
                    self.watch.reset();
                    self.say("WATCH RESET");
                    self.play(|s| &s.escapes);
                }
            }
            Action::Opt(o, d) => {
                self.change(o, d);
                self.play(|s| &s.clicks);
            }
            Action::Defaults => {
                let (screen, timer, triple) = (self.set.screen.clone(), self.set.timer, self.set.triple);
                self.set = Settings { screen, timer, triple, ..Settings::default() };
                self.say("DEFAULTS: RED ON BLACK");
                self.play(|s| &s.escapes);
            }
            Action::Quit => {
                // Esc quits on desktop; phones and browsers have their own way out.
                if !cfg!(any(target_arch = "wasm32", target_os = "android")) {
                    return false;
                }
            }
        }
        true
    }

    fn change(&mut self, o: Opt, d: i32) {
        let s = &mut self.set;
        let cycle = |n: usize, i: usize| (i as i32 + d).rem_euclid(n as i32) as usize;
        match o {
            Opt::Digits => {
                let i = digits::STYLES.iter().position(|&x| x == s.digits).unwrap_or(0);
                s.digits = digits::STYLES[cycle(digits::STYLES.len(), i)];
            }
            Opt::Unlit => s.unlit = !s.unlit,
            Opt::Flash => s.flash = !s.flash,
            Opt::Alarm => s.alarm = !s.alarm,
            Opt::Clicks => s.clicks = !s.clicks,
            Opt::Font => {
                let i = FONTS.iter().position(|&x| x == s.font).unwrap_or(0);
                s.font = FONTS[cycle(FONTS.len(), i)];
            }
            Opt::Crt => s.crt = !s.crt,
            Opt::Bright => s.bright = (s.bright as i32 + 10 * d).clamp(10, 100) as u8,
            Opt::Fg => s.fg = step_preset(&FG_PRESETS, s.fg, d),
            Opt::Bg => s.bg = step_preset(&BG_PRESETS, s.bg, d),
            Opt::FgR => s.fg[0] = step_channel(s.fg[0], d),
            Opt::FgG => s.fg[1] = step_channel(s.fg[1], d),
            Opt::FgB => s.fg[2] = step_channel(s.fg[2], d),
            Opt::BgR => s.bg[0] = step_channel(s.bg[0], d),
            Opt::BgG => s.bg[1] = step_channel(s.bg[1], d),
            Opt::BgB => s.bg[2] = step_channel(s.bg[2], d),
        }
    }

    fn opt_value(&self, o: Opt) -> String {
        let s = &self.set;
        let num = |v: u8| format!("{v:03}");
        match o {
            Opt::Digits => s.digits.name().into(),
            Opt::Unlit => on_off(s.unlit).into(),
            Opt::Flash => on_off(s.flash).into(),
            Opt::Alarm => on_off(s.alarm).into(),
            Opt::Clicks => on_off(s.clicks).into(),
            Opt::Font => s.font.name().into(),
            Opt::Crt => on_off(s.crt).into(),
            Opt::Bright => format!("{}%", s.bright),
            Opt::Fg => name_of(&FG_PRESETS, s.fg).into(),
            Opt::Bg => name_of(&BG_PRESETS, s.bg).into(),
            Opt::FgR => num(s.fg[0]),
            Opt::FgG => num(s.fg[1]),
            Opt::FgB => num(s.fg[2]),
            Opt::BgR => num(s.bg[0]),
            Opt::BgG => num(s.bg[1]),
            Opt::BgB => num(s.bg[2]),
        }
    }

    // ------------------------------------------------------------------
    // Layout

    fn portrait(&self) -> bool {
        self.h > self.w
    }

    /// The area between the HUD and the command line.
    fn content(&self) -> Rect {
        let top = 20;
        let bottom = self.h - 46;
        (8, top, self.w - 16, bottom - top)
    }

    /// Ink for a countdown's digits: they flash once it has run out.
    fn ink_for(&self, c: &Countdown) -> Ink {
        let low = self.set.flash && c.finished() && ((self.t * 2.0) as i32) % 2 == 1;
        Ink { c: if low { LOW } else { FG }, ghost: self.set.unlit }
    }

    fn start_label(c: &Countdown) -> &'static str {
        if c.clock.is_running() {
            "[S]TOP"
        } else if c.is_idle() {
            "[S]TART"
        } else {
            "RE[S]UME"
        }
    }

    fn view(&self) -> View {
        let mut v = View::default();
        match self.screen {
            Screen::Timer => self.timer_view(&mut v),
            Screen::Watch => self.watch_view(&mut v),
            Screen::Triple => self.triple_view(&mut v),
            Screen::Setup => self.setup_view(&mut v),
        }
        self.bar_view(&mut v);
        if let Some(i) = self.dialog {
            for b in &mut v.buttons {
                b.live = false;
            }
            v.dialog = Some((v.els.len(), v.buttons.len()));
            self.dialog_view(&mut v, i);
        }
        v
    }

    /// The screen buttons along the bottom.
    fn bar_view(&self, v: &mut View) {
        let (w, h) = (self.w, self.h);
        let cw = w / SCREENS.len() as i32;
        for (n, &(s, label)) in SCREENS.iter().enumerate() {
            let mut b = Button::new(Action::Screen(s), (n as i32 * cw, h - 24, cw, 24), label, 1);
            b.on = self.screen == s;
            // A dot beside screens with a clock running.
            if self.running(s) {
                let c = if b.on { BG } else { FG };
                v.els.push(El::Rect((b.x + text_w(label, 1) + 1, b.y, 2, 2), c));
            }
            v.buttons.push(b);
        }
    }

    /// Split the content area for a display beside (landscape) or above
    /// (portrait) controls `ctl_h` tall. Returns (display, controls).
    fn split(&self, ctl_h: i32) -> (Rect, Rect) {
        let (x, y, w, h) = self.content();
        if self.portrait() {
            ((x, y, w, h - ctl_h - 8), (x, y + h - ctl_h, w, ctl_h))
        } else {
            let dw = w * 11 / 20;
            ((x, y, dw, h), (x + dw + 10, y + (h - ctl_h) / 2, w - dw - 10, ctl_h))
        }
    }

    /// The two big buttons under (or beside) a display.
    fn main_buttons(&self, v: &mut View, (x, y, w): (i32, i32, i32), items: [(String, Action); 2]) -> i32 {
        let cw = cell_chars(w, 2);
        grid(v, (x + (w - grid_w(2, cw)) / 2, y), 2, (cw, 2), items.to_vec(), 2, true)
    }

    /// The big digits in `rect`, with a status line under them.
    fn display(&self, v: &mut View, (x, y, w, h): Rect, text: &str, ink: Ink, status: &str) {
        // The digits and status line together, centred in the space.
        let dh = digits::size_for(text, self.set.digits, w, (h - 16).max(10)).ceil() as i32;
        let top = y + (h - dh - 16) / 2;
        v.els.push(El::Digits((x, top, w, dh), text.into(), ink));
        v.text(centred(x, w, status, 1), top + dh + 9, status, DK);
    }

    /// A countdown's digits in `rect`. While it's reset, they show its length
    /// as `HH:MM:SS` with an arrow (`ah` tall) above and below each digit, and
    /// the digits can be dragged; otherwise they show the time left. With
    /// `status`, a line under them says what to do or what was set.
    fn countdown_display(&self, v: &mut View, (x, y, w, h): Rect, which: Which, ah: i32, status: bool) {
        let c = match which {
            Which::Main => &self.timer,
            Which::Tri(i) => &self.tri[i],
        };
        let ink = self.ink_for(c);
        let line = if status { 16 } else { 0 };
        if !c.is_idle() {
            let text = c.display_text();
            if status {
                self.display(v, (x, y, w, h), &text, ink, &format!("SET {}", format_hms(c.duration_secs, true)));
            } else {
                v.els.push(El::Digits((x, y, w, h), text, ink));
            }
            return;
        }
        let text = c.edit_text();
        let arrows = 2 * (ah + 2);
        let size = digits::size_for(&text, self.set.digits, w, (h - line - arrows).max(10)).ceil() as i32;
        let top = y + (h - size - arrows - line) / 2;
        self.edit_digits(v, (x, top + ah + 2, w, size), &text, which, ink, ah);
        if status {
            let hint = "SWIPE A DIGIT OR TAP ^ ⌄";
            v.text(centred(x, w, hint, 1), top + size + arrows + 5, hint, DIM);
        }
    }

    /// `text` (`HH:MM:SS`) in `rect`, with an up and a down arrow round every
    /// digit, worth that digit's place (an hour, ten minutes, a minute, ten
    /// seconds, a second). Pressing a digit and dragging it up or down
    /// spins it, a step every few pixels.
    fn edit_digits(&self, v: &mut View, rect: Rect, text: &str, which: Which, ink: Ink, ah: i32) {
        v.els.push(El::Digits(rect, text.into(), ink));
        for (i, &(cx, cy, cw, size)) in digits::cells(text, self.set.digits, rect).iter().enumerate() {
            let Some(step) = EDIT_STEPS.get(i).copied().flatten() else { continue };
            let (x0, x1) = (cx.round() as i32, (cx + cw).round() as i32);
            let (top, bottom) = (cy.round() as i32, (cy + size).round() as i32);
            let mut spin = Button::new(Action::Spin(which, step as i32), (x0, top, x1 - x0, bottom - top), "", 1);
            // Nothing lights up under a finger on the digit itself.
            spin.fill = Some((0, 0, 0, 0));
            v.buttons.push(spin);
            for (r, up, d) in [((x0, top - ah - 2, x1 - x0, ah), true, step), ((x0, bottom + 2, x1 - x0, ah), false, -step)] {
                let a = Action::Adjust(which, d as i32);
                v.els.push(El::Arrow(r, up, a));
                let mut b = Button::new(a, r, "", 1);
                // The arrow itself lights up instead (see `layer`).
                b.fill = Some((0, 0, 0, 0));
                v.buttons.push(b);
            }
        }
    }

    /// The preset lengths for a countdown: a 4 x 2 grid, greyed out unless
    /// the countdown is reset.
    fn presets(&self, v: &mut View, (x, y, w): (i32, i32, i32), ch: usize, which: Which, live: bool) -> i32 {
        let cw = cell_chars(w, 4);
        let items = PRESETS.iter().map(|&(l, s)| (l.to_string(), Action::Preset(which, s))).collect();
        grid(v, (x + (w - grid_w(4, cw)) / 2, y), 4, (cw, ch), items, 1, live)
    }

    /// Height of the arrows round the digits being set.
    fn arrow_h(&self) -> i32 {
        if self.portrait() {
            20
        } else {
            14
        }
    }

    fn timer_view(&self, v: &mut View) {
        let ch = if self.portrait() { 2 } else { 1 };
        let ctl_h = grid_h(1, 2) + 8 + grid_h(2, ch);
        let (disp, (cx, cy, cw, _)) = self.split(ctl_h);
        let t = &self.timer;
        self.countdown_display(v, disp, Which::Main, self.arrow_h(), true);
        let items = [(Self::start_label(t).into(), Action::Toggle(Which::Main)), ("[R]ESET".into(), Action::Reset(Which::Main))];
        let gh = self.main_buttons(v, (cx, cy, cw), items);
        self.presets(v, (cx, cy + gh + 8, cw), ch, Which::Main, t.is_idle());
    }

    fn watch_view(&self, v: &mut View) {
        let ch = if self.portrait() { 2 } else { 1 };
        let ctl_h = grid_h(1, 2) + 8 + grid_h(4, ch);
        let (disp, (cx, cy, cw, _)) = self.split(ctl_h);
        let sw = &self.watch;
        let running = sw.clock.is_running();
        let elapsed = sw.clock.elapsed();
        let status = match sw.laps.len() {
            0 => String::new(),
            1 => "1 LAP".into(),
            n => format!("{n} LAPS"),
        };
        self.display(v, disp, &format_stopwatch(elapsed), Ink { c: FG, ghost: self.set.unlit }, &status);
        let first = if running {
            "[S]TOP"
        } else if elapsed.is_zero() {
            "[S]TART"
        } else {
            "RE[S]UME"
        };
        let second = if running { ("[L]AP", Action::Lap) } else { ("[R]ESET", Action::WatchReset) };
        let gh = self.main_buttons(v, (cx, cy, cw), [(first.into(), Action::WatchToggle), (second.0.into(), second.1)]);

        // The laps, newest first, in a frame the size of the presets grid.
        let ly = cy + gh + 8;
        let lines = (grid_h(4, ch) / LH - 2) as usize;
        let cwc = cell_chars(cw, 1);
        let lx = cx + (cw - grid_w(1, cwc)) / 2;
        v.boxes(lx, ly, grid_lines(1, 1, cwc, lines));
        let (ix, iw) = (lx + CW, cwc as i32 * CW);
        if sw.laps.is_empty() {
            let s = "[L]AP SPLITS THE TIME";
            v.text(centred(ix, iw, s, 1), ly + LH + (lines as i32 * LH - 7) / 2, s, DIM);
            return;
        }
        let n = sw.laps.len();
        let shown = if n > lines { lines - 1 } else { n };
        for (row, i) in (0..n).rev().take(shown).enumerate() {
            let split = sw.laps[i] - if i > 0 { sw.laps[i - 1] } else { Duration::ZERO };
            let line = format!("LAP {:<3} {:>9} {:>9}", i + 1, format_stopwatch(split), format_stopwatch(sw.laps[i]));
            let line: String = line.chars().take(cwc).collect();
            v.text(centred(ix, iw, &line, 1), ly + LH + row as i32 * LH + 1, line, if row == 0 { FG } else { DK });
        }
        if n > shown {
            let more = format!("+{} EARLIER", n - shown);
            v.text(centred(ix, iw, &more, 1), ly + LH + shown as i32 * LH + 1, more, DIM);
        }
    }

    fn triple_view(&self, v: &mut View) {
        let (x, y, w, h) = self.content();
        let gap = 8;
        let panels: Vec<Rect> = if self.portrait() {
            let ph = (h - 2 * gap) / 3;
            (0..3).map(|i| (x, y + i * (ph + gap), w, ph)).collect()
        } else {
            let pw = (w - 2 * gap) / 3;
            (0..3).map(|i| (x + i * (pw + gap), y, pw, h)).collect()
        };
        for (i, &(px, py, pw, ph)) in panels.iter().enumerate() {
            let t = &self.tri[i];
            // Header: the timer's name and length.
            let set = format!("SET {}", format_hms(t.duration_secs, true));
            v.text(px + 2, py, format!("TIMER {}", i + 1), DK);
            v.text(px + pw - text_w(&set, 1) - 2, py, set, DIM);
            let cw = cell_chars(pw, 3).min(8);
            let gh = grid_h(1, 1);
            // A little air at the sides, so side-by-side timers don't run together.
            let inset = if self.portrait() { 0 } else { 6 };
            self.countdown_display(v, (px + inset, py + 12, pw - 2 * inset, ph - 12 - gh - 6), Which::Tri(i), 12, false);
            let label = Self::start_label(t).replace(['[', ']'], "");
            let items = vec![(label, Action::Toggle(Which::Tri(i))), ("RESET".into(), Action::Reset(Which::Tri(i))), ("SET".into(), Action::Edit(i))];
            grid(v, (px + (pw - grid_w(3, cw)) / 2, py + ph - gh), 3, (cw, 1), items, 1, true);
            if i < 2 {
                v.els.push(if self.portrait() { El::Dashed(py + ph + gap / 2, x, x + w) } else { El::VDashed(px + pw + gap / 2, y, y + h) });
            }
        }
    }

    fn setup_view(&self, v: &mut View) {
        let (x, y, w, h) = self.content();
        let portrait = self.portrait();
        let preview_h = 50;
        let (left, right, rh) = if portrait {
            ((x, w), (x, w), ((h - preview_h - 34) / 16).clamp(12, 20))
        } else {
            let half = (w - 12) / 2;
            ((x, half), (x + half + 12, half), ((h - preview_h - 6) / 8).clamp(12, 20))
        };
        // A sample of the number style, in a frame.
        let cwc = (left.1.min(240) / CW - 2) as usize;
        let px = left.0 + (left.1 - grid_w(1, cwc)) / 2;
        let lines = (preview_h / LH - 2) as usize;
        v.boxes(px, y, grid_lines(1, 1, cwc, lines));
        let inner = (px + CW + 4, y + LH, cwc as i32 * CW - 8, lines as i32 * LH);
        v.els.push(El::Digits(inner, "12:34".into(), Ink { c: FG, ghost: self.set.unlit }));

        let mut ry = y + grid_h(1, lines) + 6;
        for &(o, label) in &DISPLAY_OPTS {
            self.opt_row(v, left, ry, rh, o, label);
            ry += rh;
        }
        let mut ry = if portrait {
            v.els.push(El::Dashed(ry + 3, x, x + w));
            ry + 8
        } else {
            y
        };
        for &(o, label) in &COLOUR_OPTS {
            self.opt_row(v, right, ry, rh, o, label);
            ry += rh;
        }
        v.buttons.push(Button::new(Action::Defaults, (right.0, ry + 2, right.1, 18), "[D]EFAULTS", 1));
    }

    /// A settings row: its label, then `<  VALUE  >`. Tapping the left half
    /// of the value steps back, the right half forward.
    fn opt_row(&self, v: &mut View, (x, w): (i32, i32), y: i32, rh: i32, o: Opt, label: &str) {
        let ty = y + (rh - 7) / 2;
        v.text(x + 4, ty, label, DK);
        let vx = x + 54;
        let vw = x + w - vx;
        let mid = vx + vw / 2;
        let val = self.opt_value(o);
        v.text(centred(vx, vw, &val, 1), ty, val, FG);
        v.text(vx + 10, ty, "<", DK);
        v.text(x + w - 16, ty, ">", DK);
        v.buttons.push(Button::new(Action::Opt(o, -1), (vx, y, mid - vx, rh), "", 1));
        v.buttons.push(Button::new(Action::Opt(o, 1), (mid, y, x + w - mid, rh), "", 1));
    }

    /// The SET dialog for one of the three timers.
    fn dialog_view(&self, v: &mut View, i: usize) {
        let tall = self.h >= 400;
        let ch = if tall { 2 } else { 1 };
        // The length to set (digits with their arrows), then the presets.
        let (eh, ah) = if tall { (96, 16) } else { (62, 10) };
        let idle = self.tri[i].is_idle();
        // Title, length, presets, a note line if it's running, then [D]ONE.
        let note = if idle { 0 } else { 14 };
        let dh = (26 + eh + 6 + grid_h(2, ch) + note + 24 + LH - 1) / LH * LH;
        let (x, y) = ((self.w - DIALOG_W) / 2, (self.h - dh) / 2);
        v.els.push(El::Rect((x + 6, y + 4, DIALOG_W, dh), DIM));
        v.els.push(El::Rect((x, y, DIALOG_W, dh), BG));
        let cols = (DIALOG_W / CW) as usize;
        let rows = (dh / LH) as usize;
        let frame = (0..rows)
            .map(|r| {
                let (l, m, rr) = if r == 0 {
                    ("╔", "═", "╗")
                } else if r == rows - 1 {
                    ("╚", "═", "╝")
                } else {
                    ("║", " ", "║")
                };
                format!("{l}{}{rr}", m.repeat(cols - 2))
            })
            .collect();
        v.boxes(x, y, frame);
        let title = format!("SET TIMER {}", i + 1);
        v.text(centred(x, DIALOG_W, &title, 1), y + 13, title, FG);
        self.countdown_display(v, (x + 12, y + 26, DIALOG_W - 24, eh), Which::Tri(i), ah, false);
        let gy = y + 26 + eh + 6;
        let gh = self.presets(v, (x + 6, gy, DIALOG_W - 12), ch, Which::Tri(i), idle);
        if !idle {
            let s = "RESET IT TO CHANGE";
            v.text(centred(x, DIALOG_W, s, 1), gy + gh + 4, s, DIM);
        }
        let mut b = Button::new(Action::Done, (x + DIALOG_W / 2 - 40, y + dh - 26, 80, 18), "[D]ONE", 1);
        b.normal = FG;
        v.buttons.push(b);
    }

    // ------------------------------------------------------------------
    // Drawing

    pub fn render(&self, fb: &mut Fb) {
        fb.font = self.set.font;
        fb.clear(BG);
        let (w, h) = (self.w, self.h);

        // HUD: the name and version, the number style, what's running.
        let x = fb.text(4, 4, "RUSTY-TIMER", FG);
        let x = fb.text(x + 6, 4, &version(), DK);
        let n = self.timer.clock.is_running() as usize
            + self.watch.clock.is_running() as usize
            + self.tri.iter().filter(|t| t.clock.is_running()).count();
        let status = if n > 0 { format!("{n} RUNNING") } else { "READY".into() };
        let sx = w - 4 - text_w(&status, 1);
        let style = format!("/ {}", self.set.digits.name());
        if x + 6 + Fb::text_w(&style) + 8 <= sx {
            fb.text(x + 6, 4, &style, DIM);
        }
        fb.text(sx, 4, &status, if n > 0 { FG } else { DK });
        dashed(fb, 14, 0, w);

        // Command line with typewriter reveal and a blinking block cursor.
        let py = h - 38;
        let line: String = self.msg.chars().take(self.typed as usize).collect();
        let x = fb.text(4, py, ">", FG);
        let x = fb.text_keys(x + 6, py, &line, DK, FG, DIM, 1);
        if ((self.t * 2.5) as i32) % 2 == 0 {
            fb.text(x, py, "█", DK);
        }
        dashed(fb, h - 27, 0, w);

        let v = self.view();
        let (de, db) = v.dialog.unwrap_or((v.els.len(), v.buttons.len()));
        self.layer(fb, &v.els[..de], &v.buttons[..db], v.dialog.is_none());
        self.layer(fb, &v.els[de..], &v.buttons[db..], true);
    }

    /// Shapes, then buttons, then text and arrows. `live`: false for the
    /// screen behind a dialog, which doesn't light up.
    fn layer(&self, fb: &mut Fb, els: &[El], buttons: &[Button], live: bool) {
        for e in els {
            match e {
                El::Rect((x, y, w, h), c) => fb.rect(*x, *y, *w, *h, *c),
                El::Boxes(x, y, s) => fb.boxes(*x, *y, s, DK, DIM),
                El::Dashed(y, x0, x1) => dashed(fb, *y, *x0, *x1),
                El::VDashed(x, y0, y1) => {
                    let mut y = *y0;
                    while y < *y1 {
                        fb.rect(*x, y, 1, 4.min(y1 - y), DIM);
                        y += 6;
                    }
                }
                El::Digits(r, s, ink) => digits::draw(fb, *r, s, self.set.digits, *ink),
                El::Text(..) | El::Arrow(..) => {}
            }
        }
        let pressed = self.flash.map(|f| f.0);
        for b in buttons {
            draw_button(fb, b, b.live && self.hover == Some(b.action), b.live && pressed == Some(b.action));
        }
        for e in els {
            match e {
                El::Text(x, y, s, c, k) => {
                    fb.text_keys(*x, *y, s, *c, FG, DIM, *k);
                }
                // Arrows light up while hovered or just tapped.
                El::Arrow(r, up, a) => {
                    let on = live && (self.hover == Some(*a) || pressed == Some(*a));
                    arrow(fb, *r, *up, if on { FG } else { DK });
                }
                _ => {}
            }
        }
    }
}

/// A filled triangle pointing up or down, centred in `rect`.
fn arrow(fb: &mut Fb, (x, y, w, h): Rect, up: bool, c: u8) {
    let tw = (w as f32 * 0.45).min(h as f32 * 1.6);
    let th = (h as f32 * 0.6).min(tw * 0.55);
    let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
    let (tip, base) = if up { (cy - th / 2.0, cy + th / 2.0) } else { (cy + th / 2.0, cy - th / 2.0) };
    fb.poly(&[(cx, tip), (cx + tw / 2.0, base), (cx - tw / 2.0, base)], c);
}

/// A short alarm: three bright beeps, as a 16-bit mono WAV.
pub fn alarm_wav() -> Vec<u8> {
    let rate = 22050u32;
    let mut samples: Vec<i16> = vec![];
    for beep in 0..3 {
        let len = (rate as f32 * 0.12) as usize;
        for n in 0..len {
            let t = n as f32 / rate as f32;
            // Short fades so the beeps don't click.
            let env = (n.min(len - n) as f32 / (rate as f32 * 0.005)).min(1.0);
            let s = (t * 1760.0 * std::f32::consts::TAU).sin() * 0.7 + (t * 5280.0 * std::f32::consts::TAU).sin() * 0.2;
            samples.push((s * env * 0.8 * i16::MAX as f32) as i16);
        }
        if beep < 2 {
            samples.extend(std::iter::repeat_n(0, (rate as f32 * 0.08) as usize));
        }
    }
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(1u16.to_le_bytes()); // mono
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    for s in samples {
        out.extend(s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(w: i32, h: i32) -> App {
        let mut a = App::new(Settings::default());
        a.resize(w, h);
        a
    }

    #[test]
    fn grids_use_known_characters_and_line_up() {
        let lines = grid_lines(4, 3, 8, 2);
        for line in &lines {
            assert_eq!(line.chars().count(), 4 * 9 + 1);
            assert!(line.chars().all(|c| c == ' ' || crate::font::boxch(c).is_some()), "{line}");
        }
        assert_eq!(lines.len() as i32 * LH, grid_h(3, 2));
    }

    #[test]
    fn every_screen_fits_portrait_and_landscape() {
        for (w, h) in [(SHORT, LONG), (LONG, SHORT), (SHORT, 700), (700, SHORT)] {
            for s in [Screen::Timer, Screen::Watch, Screen::Triple, Screen::Setup] {
                let mut a = app(w, h);
                a.screen = s;
                for dialog in [None, Some(1)] {
                    a.dialog = dialog;
                    let v = a.view();
                    for b in &v.buttons {
                        let (x, y, bw, bh) = b.hit;
                        assert!(x >= 0 && y >= 0 && x + bw <= w && y + bh <= h, "{s:?} {w}x{h}: {:?} at {:?}", b.label, b.hit);
                    }
                    for e in &v.els {
                        if let El::Boxes(x, y, line) = e {
                            let fits = *x >= 0 && *y >= 20 && x + Fb::text_w(line) <= w && y + LH <= h - 40;
                            assert!(fits, "{s:?} {w}x{h}: box line at {x},{y}");
                        }
                    }
                    let mut fb = Fb::new(w, h);
                    a.render(&mut fb);
                }
            }
        }
    }

    #[test]
    fn countdowns_start_stop_and_reset() {
        let mut a = app(SHORT, LONG);
        a.run(Action::Preset(Which::Main, 120));
        assert_eq!(a.timer.duration_secs, 120);
        a.run(Action::Toggle(Which::Main));
        assert!(a.timer.clock.is_running());
        a.run(Action::Toggle(Which::Main));
        assert!(!a.timer.clock.is_running());
        a.run(Action::Reset(Which::Main));
        assert!(a.timer.is_idle());
        a.run(Action::Preset(Which::Main, 0));
        a.run(Action::Toggle(Which::Main));
        assert!(!a.timer.clock.is_running(), "a zero timer doesn't start");
    }

    #[test]
    fn clocks_keep_running_on_other_screens() {
        let mut a = app(SHORT, LONG);
        a.run(Action::Toggle(Which::Main));
        a.run(Action::Screen(Screen::Watch));
        a.run(Action::WatchToggle);
        a.run(Action::Screen(Screen::Triple));
        a.run(Action::Toggle(Which::Tri(2)));
        assert!(a.timer.clock.is_running() && a.watch.clock.is_running() && a.tri[2].clock.is_running());
        assert!(a.running(Screen::Timer) && a.running(Screen::Watch) && a.running(Screen::Triple));
    }

    #[test]
    fn settings_step_and_reset_to_red_on_black() {
        let mut a = app(SHORT, LONG);
        a.change(Opt::Digits, 1);
        assert_eq!(a.set.digits, digits::Style::Pixel);
        a.change(Opt::Digits, -2);
        assert_eq!(a.set.digits, digits::Style::Plain);
        a.change(Opt::Fg, 1);
        a.change(Opt::Bright, -1);
        assert_eq!(a.set.bright, 90);
        a.run(Action::Defaults);
        assert_eq!((a.set.fg, a.set.bg, a.set.bright), ([255, 0, 0], [0, 0, 0], 100));
    }

    fn arrows(a: &App, which: Which) -> Vec<i32> {
        a.view()
            .buttons
            .iter()
            .filter(|b| b.live)
            .filter_map(|b| match b.action {
                Action::Adjust(w, d) if w == which => Some(d),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_digit_has_an_up_and_a_down_arrow_while_reset() {
        let mut a = app(SHORT, LONG);
        assert_eq!(arrows(&a, Which::Main), [36000, -36000, 3600, -3600, 600, -600, 60, -60, 10, -10, 1, -1]);
        a.run(Action::Adjust(Which::Main, 10));
        assert_eq!(a.timer.duration_secs, 310);
        a.run(Action::Adjust(Which::Main, -3600));
        assert_eq!(a.timer.duration_secs, 0, "never below zero");
        a.run(Action::Adjust(Which::Main, 60));
        a.run(Action::Toggle(Which::Main));
        assert!(arrows(&a, Which::Main).is_empty(), "no arrows while it runs");
        a.run(Action::Adjust(Which::Main, 60));
        assert_eq!(a.timer.duration_secs, 60, "and no changes");

        a.screen = Screen::Triple;
        for i in 0..3 {
            assert_eq!(arrows(&a, Which::Tri(i)).len(), 12, "timer {} sets inline", i + 1);
        }
        a.dialog = Some(1);
        assert_eq!(arrows(&a, Which::Tri(1)).len(), 12, "and in its SET dialog");
    }

    #[test]
    fn dragging_a_digit_spins_it_by_its_step() {
        let mut a = app(SHORT, LONG);
        a.timer.duration_secs = 0;
        a.spin = Some(Spin { which: Which::Main, step: 60, y0: 100.0, done: 0 });
        a.spin_to(100.0 - 3.5 * SPIN_PX);
        assert_eq!(a.timer.duration_secs, 180, "three steps up: three minutes");
        a.spin_to(100.0 - 1.2 * SPIN_PX);
        assert_eq!(a.timer.duration_secs, 60, "back down two");
        a.spin = Some(Spin { which: Which::Main, step: 10, y0: 50.0, done: 0 });
        a.spin_to(50.0 + 2.0 * SPIN_PX);
        assert_eq!(a.timer.duration_secs, 40, "down twenty seconds");
    }

    #[test]
    fn the_alarm_is_a_wav() {
        let w = alarm_wav();
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
    }
}


