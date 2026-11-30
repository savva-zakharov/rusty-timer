#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod digits;
mod fb;
mod font;
mod palette;
mod settings;
mod timers;

use macroquad::prelude::*;
use std::time::Duration;

fn arg(flag: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
}

fn flag(flag: &str) -> bool {
    std::env::args().any(|a| a == flag)
}

fn conf() -> Conf {
    Conf {
        window_title: "RUSTY-TIMER".to_owned(),
        // Portrait first: the base screen is 315 x 560 (9:16). The window can
        // be resized to any shape; landscape switches to the side-by-side layout.
        window_width: 450,
        window_height: 800,
        window_resizable: true,
        // In the browser, render at the device's real pixel density so phones get
        // crisp pixels instead of an upscaled blur.
        high_dpi: cfg!(target_arch = "wasm32"),
        // Window and taskbar icon (Windows, macOS). Android and the web get
        // theirs from android/res and the page's <link rel="icon">.
        icon: app_icon(),
        ..Default::default()
    }
}

/// assets/icon.png (built in), scaled to the window icon's three sizes.
fn app_icon() -> Option<macroquad::miniquad::conf::Icon> {
    let img = Image::from_file_with_format(include_bytes!("../assets/icon.png"), Some(ImageFormat::Png)).ok()?;
    let (w, h) = (img.width as usize, img.height as usize);
    let mut icon = macroquad::miniquad::conf::Icon { small: [0; 16 * 16 * 4], medium: [0; 32 * 32 * 4], big: [0; 64 * 64 * 4] };
    scale_rgba(&img.bytes, w, h, &mut icon.small, 16);
    scale_rgba(&img.bytes, w, h, &mut icon.medium, 32);
    scale_rgba(&img.bytes, w, h, &mut icon.big, 64);
    Some(icon)
}

/// Shrink (or stretch) a w x h RGBA image into a square `n` x `n` one,
/// averaging the source pixels under each output pixel. Colours are weighted
/// by alpha, so transparent pixels don't darken the edges.
fn scale_rgba(src: &[u8], w: usize, h: usize, out: &mut [u8], n: usize) {
    for oy in 0..n {
        for ox in 0..n {
            let (x0, x1) = (ox as f32 * w as f32 / n as f32, (ox + 1) as f32 * w as f32 / n as f32);
            let (y0, y1) = (oy as f32 * h as f32 / n as f32, (oy + 1) as f32 * h as f32 / n as f32);
            let mut acc = [0f32; 4];
            let mut area = 0f32;
            for sy in y0 as usize..(y1.ceil() as usize).min(h) {
                let fy = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
                for sx in x0 as usize..(x1.ceil() as usize).min(w) {
                    let f = fy * (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
                    let p = &src[(sy * w + sx) * 4..][..4];
                    let a = p[3] as f32 * f;
                    for c in 0..3 {
                        acc[c] += p[c] as f32 * a;
                    }
                    acc[3] += a;
                    area += f;
                }
            }
            let o = &mut out[(oy * n + ox) * 4..][..4];
            if acc[3] > 0.0 {
                for c in 0..3 {
                    o[c] = (acc[c] / acc[3]).round() as u8;
                }
            }
            o[3] = (acc[3] / area.max(1e-6)).round() as u8;
        }
    }
}

#[macroquad::main(conf)]
async fn main() {
    keep_screen_on();
    // `--shot out.png [--size WxH] [--screen NAME] [--digits NAME] [--unlit]
    // [--demo] [--dialog N]` renders one frame of that screen to a PNG and exits.
    let shot = arg("--shot");
    let shot_size = arg("--size").and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<i32>().ok()?, h.parse::<i32>().ok()?))
    });

    let mut saved = if shot.is_some() { settings::Settings::default() } else { settings::load() };
    if let Some(s) = arg("--screen") {
        saved.screen = s;
    }
    if let Some(d) = arg("--digits").and_then(|d| digits::Style::by_name(&d)) {
        saved.digits = d;
    }
    if let Some(f) = arg("--font").and_then(|f| font::Style::by_name(&f)) {
        saved.font = f;
    }
    if flag("--unlit") {
        saved.unlit = true;
    }
    let mut app = app::App::new(saved);
    if let Some(s) = arg("--screen").and_then(|s| app::Screen::by_name(&s)) {
        app.screen = s;
    }
    if flag("--demo") {
        demo(&mut app);
    }
    if let Some(i) = arg("--dialog").and_then(|d| d.parse::<usize>().ok()).filter(|&i| (1..=3).contains(&i)) {
        app.dialog = Some(i - 1);
    }
    if shot.is_none() {
        app.say("READY");
    }

    let mut sound_loader = shot.is_none().then(|| {
        let root = assets_dir();
        macroquad::experimental::coroutines::start_coroutine(async move { load_sounds(&root).await })
    });
    let mut kept = app.settings();

    let mut size = (0, 0);
    let mut fb = fb::Fb::new(1, 1);
    let mut image = Image::gen_image_color(1, 1, BLACK);
    let mut tex = Texture2D::from_image(&image);

    loop {
        if sound_loader.as_ref().is_some_and(|c| c.is_done()) {
            if let Some(s) = sound_loader.take().and_then(|c| c.retrieve()) {
                app.sounds = s;
            }
        }
        // The framebuffer is 315 x 560 in portrait (560 x 315 in landscape),
        // grown along the long side to match the window, then scaled up.
        let want = shot_size.unwrap_or_else(|| app::screen_size(screen_width(), screen_height()));
        if want != size {
            size = want;
            fb = fb::Fb::new(size.0, size.1);
            image = Image::gen_image_color(size.0 as u16, size.1 as u16, BLACK);
            tex = Texture2D::from_image(&image);
            tex.set_filter(FilterMode::Nearest);
            app.resize(size.0, size.1);
        }
        let (w, h) = size;
        let s = (screen_width() / w as f32).min(screen_height() / h as f32);
        let ox = ((screen_width() - w as f32 * s) / 2.0).floor();
        let oy = ((screen_height() - h as f32 * s) / 2.0).floor();
        let (mx, my) = mouse_position();
        let dt = get_frame_time().min(0.05);

        if !app.update(dt, ((mx - ox) / s, (my - oy) / s)) {
            break;
        }
        if shot.is_none() {
            let now = app.settings();
            if now != kept {
                settings::save(&now);
                kept = now;
            }
        }
        let pal = app.palette();
        app.render(&mut fb);
        fb.write_rgba(&mut image.bytes, &pal);
        tex.update(&image);

        let bg = pal[palette::BG as usize];
        clear_background(Color::from_rgba(bg[0], bg[1], bg[2], 255));
        draw_texture_ex(&tex, ox, oy, WHITE, DrawTextureParams { dest_size: Some(vec2(w as f32 * s, h as f32 * s)), ..Default::default() });
        if app.set.crt && s >= 2.0 {
            let lh = (s / 3.0).max(1.0).floor();
            let col = Color::new(0.0, 0.0, 0.0, 0.38);
            for r in 0..h {
                draw_rectangle(ox, (oy + (r + 1) as f32 * s).round() - lh, w as f32 * s, lh, col);
            }
        }
        if let Some(path) = &shot {
            save_shot(&fb, &pal, path, 3, app.set.crt);
            break;
        }
        next_frame().await
    }
}

/// Clocks part-way through, for screenshots: the timer with 3:21 to go, the
/// watch with laps, timer 2 just run out, timer 3 paused.
fn demo(app: &mut app::App) {
    app.timer.duration_secs = 300;
    app.timer.clock.set(Duration::from_millis(98_400), true);
    app.watch.laps = vec![Duration::from_millis(61_230), Duration::from_millis(119_870), Duration::from_millis(181_020)];
    app.watch.clock.set(Duration::from_millis(203_456), true);
    app.tri[0].duration_secs = 90;
    app.tri[0].clock.set(Duration::from_millis(47_200), true);
    app.tri[1].duration_secs = 300;
    app.tri[1].clock.set(Duration::from_millis(304_500), true);
    app.tri[1].rung = Some(4);
    app.tri[2].duration_secs = 1200;
    app.tri[2].clock.set(Duration::from_millis(400_000), false);
    app.say("TIMER 2 DONE");
    app.finish_typing();
}

/// A timer is no use if the phone locks itself: keep the screen on while
/// the app is open (Android's FLAG_KEEP_SCREEN_ON, set through JNI).
#[cfg(target_os = "android")]
fn keep_screen_on() {
    use macroquad::miniquad::native::android::{attach_jni_env, ndk_sys, ACTIVITY};
    const FLAG_KEEP_SCREEN_ON: ndk_sys::jint = 0x80;
    unsafe {
        let env = attach_jni_env();
        let e = &**env;
        let clear = |env: *mut ndk_sys::JNIEnv| {
            if (e.ExceptionCheck.unwrap())(env) != 0 {
                (e.ExceptionClear.unwrap())(env);
                return true;
            }
            false
        };
        let cls = (e.GetObjectClass.unwrap())(env, ACTIVITY);
        let get_window = (e.GetMethodID.unwrap())(env, cls, c"getWindow".as_ptr(), c"()Landroid/view/Window;".as_ptr());
        if clear(env) || get_window.is_null() {
            return;
        }
        let window = (e.CallObjectMethod.unwrap())(env, ACTIVITY, get_window);
        if clear(env) || window.is_null() {
            return;
        }
        let wcls = (e.GetObjectClass.unwrap())(env, window);
        let add_flags = (e.GetMethodID.unwrap())(env, wcls, c"addFlags".as_ptr(), c"(I)V".as_ptr());
        if clear(env) || add_flags.is_null() {
            return;
        }
        (e.CallVoidMethod.unwrap())(env, window, add_flags, FLAG_KEEP_SCREEN_ON);
        if clear(env) {
            eprintln!("rusty-timer: couldn't keep the screen on");
        }
    }
}

#[cfg(not(target_os = "android"))]
fn keep_screen_on() {}

/// Where to load the sounds from: `assets/` next to index.html on the web,
/// in the working directory or next to the executable on desktop.
fn assets_dir() -> String {
    if cfg!(target_arch = "wasm32") || cfg!(target_os = "android") || std::path::Path::new("assets").is_dir() {
        return "assets".into();
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("assets")))
        .filter(|d| d.is_dir())
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_else(|| "assets".into())
}

async fn load_sounds(root: &str) -> app::Sounds {
    app::Sounds {
        clicks: load_numbered(root, "click", 6).await,
        enters: load_numbered(root, "enter", 3).await,
        escapes: load_numbered(root, "escape", 3).await,
        alarm: macroquad::audio::load_sound_from_bytes(&app::alarm_wav()).await.ok(),
    }
}

/// `sounds/<stem>1.wav` .. `<stem><count>.wav`, each also tried capitalised
/// (web servers are case-sensitive). Missing files are skipped.
async fn load_numbered(root: &str, stem: &str, count: usize) -> Vec<macroquad::audio::Sound> {
    let cap = stem[..1].to_ascii_uppercase() + &stem[1..];
    let mut out = vec![];
    for n in 1..=count {
        for name in [format!("{stem}{n}.wav"), format!("{cap}{n}.wav")] {
            if let Ok(s) = macroquad::audio::load_sound(&format!("{root}/sounds/{name}")).await {
                out.push(s);
                break;
            }
        }
    }
    out
}

fn save_shot(fb: &fb::Fb, pal: &[palette::Rgb; palette::SLOTS], path: &str, k: i32, crt: bool) {
    let (w, h) = (fb.w * k, fb.h * k);
    let mut img = Image::gen_image_color(w as u16, h as u16, BLACK);
    for y in 0..h {
        let scan = crt && (h - 1 - y) % k == k - 1;
        for x in 0..w {
            // export_png writes rows bottom-up, so sample the framebuffer flipped.
            let rgb = pal[fb.get(x / k, (h - 1 - y) / k) as usize];
            let f = if scan { 0.62 } else { 1.0 };
            let o = ((y * w + x) * 4) as usize;
            img.bytes[o] = (rgb[0] as f32 * f) as u8;
            img.bytes[o + 1] = (rgb[1] as f32 * f) as u8;
            img.bytes[o + 2] = (rgb[2] as f32 * f) as u8;
            img.bytes[o + 3] = 255;
        }
    }
    img.export_png(path);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_scales_to_the_window_sizes() {
        let icon = super::app_icon().expect("assets/icon.png decodes");
        assert_eq!(icon.big[(32 * 64 + 32) * 4 + 3], 255, "opaque");
    }
}
