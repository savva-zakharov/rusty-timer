# rusty-timer

A timer for a dark room, in Rust, drawn like rusty-sudoku: a palette-indexed
framebuffer scaled up with optional CRT scanlines, the same 5x7 terminal font,
box drawing frames and `[K]EY` buttons. Everything is drawn in one colour on one
background, red on pure black by default, so on an OLED phone the unlit pixels
stay off.

```bash
cargo run --release
```

## Screens

The bar along the bottom switches between four screens. Every clock keeps running
whichever screen is showing, and a dot beside a screen's name means a clock on it
is running. The HUD at the top shows how many are running.

| Screen | What it does |
| --- | --- |
| `[1]TIMER` | One countdown. `[S]TART` / `[S]TOP` / `RE[S]UME` and `[R]ESET`. While it's reset, set its length on the digits (see below) or pick one from the grid (1M to 1H). |
| `[2]WATCH` | A stopwatch to a hundredth of a second. `[L]AP` while it runs, `[R]ESET` while it's stopped. The last laps are listed, newest first: lap time, then total. |
| `[3]TRIPLE` | Three countdowns, stacked in portrait and side by side in landscape. Each has START / STOP, RESET and SET, and is set on its digits like the single timer. SET opens a dialog with the digits and the preset grid. |
| `[4]SETUP` | Settings (see below), with a sample of the number style at the top. |

### Setting a length

While a countdown is reset, it shows its length as `H:MM:SS` (up to 9:59:59) with
an arrow above and below every digit:

- **Tap an arrow** to add or take one of that digit's step: an hour, ten minutes, a
  minute, ten seconds or a second. Steps carry over, so tapping up on the
  tens-of-seconds digit of `0:00:55` gives `0:01:05`, and the length never goes
  below zero.
- **Swipe a digit** up or down to change it by several steps at once: one step for
  every 8 of the app's pixels (`SPIN_PX`; under 2 mm on a phone held upright) the
  finger moves, and back again if it reverses. Swipe the minutes digit up a little for a few minutes, further
  for more.

Once the countdown is started, the arrows go and the digits show the time left.
`[R]ESET` brings them back.

When a countdown runs out, its digits flash and it counts on into overtime
(`-00:12`). It beeps when it runs out, then again every 3 seconds for the first
minute. The command line (`>`) types out what happened.

## Settings

Tap the left half of a row to step back, the right half to step forward.

| Row | Choices |
| --- | --- |
| NUMBERS | 8-SEGMENT (an LCD with a point), PIXEL (5x7 dots), NIXIE (glowing tubes), NORMAL (plain figures) |
| UNLIT | faint unlit segments, dots or nixie cathodes behind the lit ones |
| FLASH | a finished timer's digits flash |
| ALARM | a finished timer beeps |
| CLICKS | button and typing clicks |
| FONT | STANDARD, LARGE or SERIF text (rusty-sudoku's styles) |
| CRT | scanlines |
| BRIGHT | the foreground's brightness, 10% to 100% (the background stays as it is) |
| COLOUR, R, G, B | the foreground: RED, DEEP RED, AMBER, ORANGE, GREEN, CYAN, BLUE or WHITE, or any colour mixed with R, G and B (16 steps each) |
| BACK, R, G, B | the background: BLACK, CHARCOAL, NAVY, MAROON, GREY or WHITE, or mixed |

`[D]EFAULTS` goes back to red on black. All other shades (labels, frames, unlit
segments, nixie glow) are mixed from these two colours.

The settings, the screen last shown and the timers' lengths are saved as
`key=value` lines: `%APPDATA%\rusty-timer\settings.txt` on Windows, the app's
files folder on Android, and localStorage (`rusty-timer-settings`) on the web.

## Keys

| Key | Action |
| --- | --- |
| `1`–`4`, `Tab` | switch screens |
| `S` / `Space` | start or stop the timer or the stopwatch |
| `R` | reset |
| `L` | lap |
| `Q` / `W` / `E` | start or stop timer 1 / 2 / 3 (`[3]TRIPLE`) |
| `D` / `Enter` | close the SET dialog; `D` resets the settings on `[4]SETUP` |
| `Esc` | close the dialog, or quit (desktop) |

## Screen

The base screen is 315 x 560 in portrait (9:16), 560 x 315 in landscape, grown
along the long side to fill the window and scaled up with square pixels. In
landscape the digits sit on the left and the buttons on the right.

## Web version

From PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File web/build.ps1
```

From Git Bash: `bash web/build.sh`. Then serve `dist/`:

```bash
npx --yes serve@14 dist --listen tcp://0.0.0.0:8081 --no-clipboard
```

Open `http://<this-machine's-LAN-IP>:8081` on a phone on the same network. The page
asks the browser to keep the screen awake (the Screen Wake Lock API, where it's
supported, after the first tap).

`web/gl.js` and `web/audio.js` are miniquad's and quad-snd's loaders, the same as
rusty-sudoku's; copy them again if the macroquad version in `Cargo.lock` changes.

## Android

The app keeps the screen on while it's open (`FLAG_KEEP_SCREEN_ON`, set through
JNI at start-up), runs fullscreen, and its clocks use `CLOCK_BOOTTIME`, so they
stay right even if the phone sleeps. A timer that runs out while the app is in
the background only beeps once you're back in it.

## Release builds (GitHub Actions)

Pushing a tag builds the app for Windows, Linux and Android and publishes the
builds as a GitHub release named after the tag (`.github/workflows/release.yml`),
exactly as rusty-sudoku does:

```bash
git tag v0.1
```

```bash
git push origin v0.1
```

| File | Contents |
| --- | --- |
| `rusty-timer-<tag>-windows-x64.zip` | `rusty-timer.exe`, `assets/` and this README |
| `rusty-timer-<tag>-linux-x64.tar.gz` | the `rusty-timer` binary, `assets/` and this README |
| `rusty-timer-<tag>-android.apk` | the app for Android 5 and later, portrait or landscape as the phone is held |

- The Android build uses `cargo quad-apk` at a pinned commit, with the runner's
  SDK and NDK. Its settings are under `[package.metadata.android]` in
  `Cargo.toml`. The app id is `io.github.savvazakharov.rusty_timer`. The package
  name must end in `rusty-timer`, the binary's name.
- Before the APK goes into a release, it's installed and launched on an Android
  10 and an Android 15 emulator and must still be running 25 seconds later
  (`.github/android-smoke-test.sh`).
- Set the `ANDROID_KEYSTORE` (base64 `.jks`) and `ANDROID_KEYSTORE_PASSWORD`
  repository secrets so every build is signed with the same key. Without them,
  each run signs with a throwaway key.
- The icon is `assets/icon.png`. `python android/icons.py` (needs Pillow) makes the
  Android launcher icons from it.

## Screenshots

```bash
cargo run --release -- --shot timer.png --size 315x560 --demo
cargo run --release -- --shot watch.png --size 315x560 --demo --screen watch --digits pixel
cargo run --release -- --shot triple.png --size 315x560 --demo --screen triple --digits nixie --unlit
cargo run --release -- --shot set.png --size 315x560 --demo --screen triple --dialog 3
cargo run --release -- --shot setup.png --size 560x315 --screen setup --digits normal
```

`--demo` puts the clocks part-way through: the timer with 3:21 to go, the
stopwatch with three laps, timer 2 just run out and timer 3 stopped.

## Code

- `src/app.rs`: the screens, layouts, input, sounds and drawing
- `src/digits.rs`: the four number styles, drawn into the framebuffer
- `src/timers.rs`: the clocks, countdowns, stopwatch and time formats
- `src/palette.rs`: the palette slots, all mixed from the two colours
- `src/fb.rs`, `src/font.rs`: the framebuffer and font, from rusty-sudoku
- `src/settings.rs`: saving and loading settings
- `src/main.rs`: the window, main loop, screenshots and Android keep-awake
