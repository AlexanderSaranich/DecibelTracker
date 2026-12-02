# Decibel Tracker

A desktop app written in Rust that listens to your microphone and shows the
sound level in decibels in real time on a colour-coded grade scale.

![Meter](docs/meter.png)

## Features

- **Live meter.** Reads microphone audio and shows the level in dB, with Fast (125 ms) or Slow (1 s) time weighting.
- **Decibel grade scale.** A vertical meter split into colour bands: Faint, Quiet, Moderate, Loud, Very Loud, Dangerous and Painful. It has a level pointer and a peak-hold marker.
- **Context.** Shows which everyday sound is closest to the current level and, from 85 dB up, the recommended maximum daily exposure (NIOSH).
- **Statistics.** Tracks peak, min, max and energy-average (Leq) levels, plus a 30-second history graph.
- **About Decibels menu.** Explains the decibel scale, lists common everyday sounds by level and gives safe-listening-time limits.
- **Settings.** Lets you choose the input device, the response speed and a calibration offset.

![About Decibels](docs/about.png)

## Build & run

You need a Rust toolchain (https://rustup.rs).

```bash
cargo run --release
```

Pass `--about` to open the About Decibels window at startup.

### Linux dependencies

On Debian or Ubuntu:

```bash
sudo apt install libasound2-dev pkg-config libxkbcommon-x11-0
```

macOS and Windows need no extra packages. On macOS, allow microphone access when the system asks.

## About accuracy

A microphone reports levels relative to its own maximum (dBFS), not true sound
pressure. The app adds a calibration offset (100 dB by default) to estimate
dB SPL. Readings are unweighted (not A-weighted). For better accuracy, compare
against a real sound level meter and adjust the offset in
**Settings → Microphone & calibration**.

## Project layout

- `src/audio.rs` handles microphone capture (cpal), RMS, dBFS conversion and time weighting.
- `src/levels.rs` holds the grade scale, everyday-sound examples and exposure limits.
- `src/main.rs` contains the egui user interface.

Run the tests with `cargo test`.
