<p align="center">
  <img src="assets/rigwerk-pedal.svg" alt="RigWerk" width="120">
</p>

<p align="center">
  <a href="https://github.com/sreichholf/rigwerk/actions/workflows/ci.yml?query=branch%3Amaster"><img src="https://github.com/sreichholf/rigwerk/actions/workflows/ci.yml/badge.svg?branch=master" alt="CI"></a>
  <a href="https://github.com/sreichholf/rigwerk/blob/master/LICENSE"><img src="https://img.shields.io/github/license/sreichholf/rigwerk" alt="License: GPL-3.0-or-later"></a>
</p>

# RigWerk

Run an audio interface through effects and out to any other device, even
when the two don't share a clock. Guitar into one interface, EQ, plugins
and a gate, then out to monitors, headphones and a stream at once.

Linux (PipeWire, ALSA) and Windows (ASIO, WASAPI). Alpha: expect rough
edges.

![The board](docs/screenshots/board.png)

## Features

- **Any input to any output**, across clocks and sample rates, with drift
  correction.
- **Up to four paths**, each with EQ, a compressor, VST3/CLAP/LV2
  effects and a noise gate.
  Paths stay time-aligned on every output.  An effects return runs one
  reverb or delay on every path's sends.
- **Double and pitch shifter**, first in each path.  Double plays a copy
  late, 5–60 ms, with a little drift, for a second amp panned against the
  original.  The pitch shifter drops or raises the whole guitar by up to
  an octave, with 4–40 ms of delay.  Built for single notes and power
  chords; full chords chorus, less with a longer delay.
- **NAM blocks.** Load Neural Amp Modeler `.nam` captures straight into a
  path and stack them, e.g. a drive pedal into an amp, with automatic level
  matching. No plugin needed.
- **Cab IRs.** Load a `.wav` impulse response per path, with level, low
  and high cut and polarity. No added latency.
- **Several outputs at once**, plus a virtual output other apps can record.
- **Low latency**, showing the rates and buffers the drivers really opened.
- **Safety limiter** on every output (−1 dBFS).
- **Tuner, metronome and recorder** built in.
- **Sessions** save and restore the whole setup.

The full tour of every screen is in the [manual](docs/manual.md).

## Screenshots

### Mixer

The same rig as strips, each with its meter and fader.

![The mixer](docs/screenshots/console.png)

### EQ

![The EQ sheet](docs/screenshots/eq-sheet.png)

### Output settings

Channel map, per-path level, polarity and timing on one output.

![The output sheet](docs/screenshots/output-sheet.png)

### Match paths

Each path is measured after its chain and brought to the same loudness
before its fader.

![The Match paths sheet](docs/screenshots/match-paths.png)

### Tuner

![The tuner](docs/screenshots/tuner.png)

## Build and run

CI uploads a Linux AppImage and archive and a Windows exe on every push
to `master`; `v*` tags publish them as GitHub Releases, and
`gh workflow run CI --ref <branch>` builds them for any branch. With Rust
1.95 or newer:

```bash
cargo run --release
```

- **Linux:** X11 or Wayland, plus `libpipewire-0.3-dev` and
  `libasound2-dev` (Debian/Ubuntu). For the lowest latency with ALSA
  devices, join the `audio` group for real-time threads. The AppImage
  runs after `chmod +x`; without FUSE, set `APPIMAGE_EXTRACT_AND_RUN=1`.
  The archive's `./install.sh` copies RigWerk to `~/.local` with its
  launcher entry and icon (`./install.sh --uninstall` removes them; a
  prefix is the optional last argument). Both link the system's PipeWire,
  ALSA and X11 or Wayland libraries rather than bundling them. They are
  built on Debian 12 and need glibc 2.36 and PipeWire 0.3.50 or
  newer: Debian 12, Ubuntu 24.04, current Fedora and Arch. Ubuntu 22.04
  ships PipeWire 0.3.48 and has to build from source. Releases up to
  v0.14.1 were built on Ubuntu 24.04 and need glibc 2.39 (Debian 13,
  Ubuntu 24.04).
- **Windows:** MSVC toolchain. ASIO drivers are optional. The release
  archive is a single `.exe` and needs nothing beside it.

## Keys

| Key | Does |
| --- | --- |
| Ctrl+Shift+M | Mute the master |
| Ctrl+T | Tuner |
| Ctrl+, | Setup |
| Ctrl+S / Ctrl+Shift+S | Save session / save as new |
| Ctrl+F | Effect browser |
| Ctrl++ / Ctrl+− / Ctrl+0 | UI size |
| Esc | Close the top popup, sheet or screen |

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
```

Guidelines: [`AGENTS.md`](AGENTS.md). Known gaps:
[`docs/open-items.md`](docs/open-items.md). Screenshots:
[`docs/screenshots`](docs/screenshots/README.md).

## License

[GPL-3.0-or-later](LICENSE). Bundled fonts: Barlow under the
[OFL 1.1](assets/fonts/BarlowOFL.txt), IBM Plex subsets (renamed RigWerk
Sans/Mono) under the [OFL 1.1](assets/fonts/OFL.txt), and egui's
fallback fonts (Ubuntu Font Licence, MIT). NAM inference is
[nam-rs](https://github.com/OpenSauce/nam-rs), MIT. VST3 and ASIO are
Steinberg technology with their own terms.
