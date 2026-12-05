# Open items

What is known to be missing or limited.  The rest of the old plans and the
code review has landed; that history is in git.

## Features

- RigWerk Out, the virtual output, is played by the PipeWire duplex node alone.  The
  two-stream bridge (a mixed bridge, or the duplex fallback) does not
  play it; its other extra outputs play.
- A take on an extra output with more than eight channels still includes
  the metronome click: those devices share one lane past channel eight, so
  the ring carries only their played lanes.  Up to eight channels carry the
  click-free lanes.
- The built-in compressor has no look-ahead, so the first transient passes
  at the previous gain; it has no sidechain high-pass, no parallel mix and a
  program-independent release, and there is one instance per path.
- The compressor's detector is the raw peak, so at short release times
  the gain can still ripple within a cycle of a low note.  A peak hold
  or a smoothed detector might keep it steadier.
- A VST3 editor cannot open in a Wayland session with no X server.
  RigWerk's VST3 host (`audio/vst3`) opens Linux editors as X11 windows
  only and does not implement `IWaylandHost` / `IWaylandFrame`; XWayland
  with `DISPLAY` set works.  The plugin still runs, and RigWerk's
  parameter panel still opens.
- A VST3 bundle without `moduleinfo.json` (built with an SDK before
  3.7) is listed as one effect named after the bundle, because the scan
  never loads a binary (`audio/vst3/scan.rs`).  Loading it takes the
  factory's first audio class, so a second class in such a bundle cannot
  be picked, and an instrument in one is listed too.
- LV2 effects use RigWerk's parameter panel only; their X11 and Windows
  UIs are not embedded yet.
- The LV2 host is effects-only: no MIDI, time position, `patch:`
  parameters, CV ports or presets, and atom ports are connected empty.  A
  plugin whose only controls are `patch:writable` properties therefore has
  no panel controls.  An optional CV port gets a silent buffer, an optional
  port of a kind the host cannot use is connected to NULL, and a required
  one is a load error.  Atom ports are only connected to `atom:Sequence`;
  a required atom port that lists no such `atom:bufferType` is the same
  load error.  The scan lists such a plugin with the loader's own error.
- LV2 plugins that require a fixed or power-of-two block length, `log:log`,
  `state:makePath`, `instance-access`, `data-access`, `resize-port` or an
  option the host does not supply are listed with an error and refuse to
  load.  A default state (`state:loadDefaultState`) restores only the
  values that have a plain atom form: paths, URIs, numbers, booleans and
  strings.  `state:mapPath` keeps the path it is given, so a saved sample
  or impulse response path is absolute and does not move with the session.
- LV2 worker responses are delivered before a `run`; a bypassed effect
  keeps them, and values set while no audio runs stay queued until the
  next processed block.  State saves keep only `LV2_STATE_IS_POD` values
  and accept empty values (some plugins store empty defaults).  An LV2
  state value whose body contains URIDs (an `atom:Object` or a sequence)
  is stored opaque and only round-trips in the process that saved it.  A
  top-level `atom:URID` is stored as the URI.
- A file input at another rate is resampled with the bridge's kernel, so
  the bridge's resampler limit below holds for it too.  A take started
  with such a file lines up with the resampled file: ring frame `k` is the
  file at frame `start + k × file rate / run rate`, with no added delay,
  so a file sample between two output frames lands as the interpolation
  of the two.  A file with more than two channels plays its first two.  A bridge restart reopens the file where it stood, paused.
- A take started with the file input (Rec on a stopped file) is sample
  exact only where the file reaches the clock output 1:1: a PipeWire
  duplex graph, or a bridge with drift correction off at one rate.  The
  drift resampler starts it within half a sample of the file, then the
  take is the file resampled at the clocks' drift.  A take of the Windows
  virtual output starts when the clock output plays the file, up to that
  output's bridge buffer early.  A dropout before the file's first sample
  plays starts the take on the next frame.

## Not reproduced

- A sink starving under Low latency.  The sink monitor behind the
  console's silence warning (the issues drawer row for an output that went
  quiet) reads a live PipeWire graph (see "A PipeWire graph without
  hardware" in `AGENTS.md`), but the starving case has not been seen.
- Plugin editors on a real X11 desktop and on Windows.  The editor test
  opens and closes AGain's editor under Xvfb and on the Windows CI
  runner; nobody has used an editor by hand on our own VST3 host yet.

### How to verify

Manual or hardware checks; none was run for this note.  For each, record
the build (`git rev-parse --short HEAD`), the OS and version, the device,
the rate and buffer the driver opened, and the result.

**A sink starving under Low latency.**  On Linux, run the null-sink recipe
in `AGENTS.md` ("A PipeWire graph without hardware") so `test_sink` is the
default, and check the monitor alone first:

```bash
pw-cat -p tone.wav &
cargo test --locked sink_monitor_reads_the_default_sink -- --ignored --nocapture
```

With the tone playing it prints `Some(~0.5)`; with the sink idle it prints
`None`, never `Some(0.0)`.  Then start RigWerk on the same graph, pick the
`test_sink` output (or the ALSA `pipewire` shim, which follows the default)
as the clock output, turn Low latency on, and feed the paths a steady
300 Hz sine: *Open file…* on the input strip, *Loop* on.  Confirm with
`pw-link -l` that the sink monitor is linked, and that the path meter in
RigWerk is loud.

- Steady state: no *Output may be silent* row while the tone plays.
- Starving: saturate the CPU (`stress-ng --cpu 0 --timeout 60s`, or one
  `yes > /dev/null` per core) until `pw-top` shows xruns on the RigWerk or
  `test_sink` node, or force a smaller graph buffer (`pw-metadata -n
  settings 0 clock.force-quantum 32`; write `0` back after, and restart the
  bridge if it asks).  Pass: *Output went silent under low latency* (error)
  appears within about 1.5 s and clears about 1 s after the monitor hears
  the tone again.
- Desktop mute: mute the RigWerk stream in the desktop mixer while the
  tone plays.  Pass: *Output may be silent under low latency* (warning,
  about 3 s), not the error, and it clears on unmute.
- Fail: the row appears while the monitor hears the signal, never appears
  over about 10 s of loud sent signal with a silent monitor, or appears
  while parked (master mute, clock output mute, nothing routed).

**Plugin editors by hand.**  Build the fixtures and run the automated
open/close first; it exercises the host, not a person:

```bash
scripts/vst3-fixtures.sh .vst3-fixtures
RIGWERK_VST3_FIXTURES=.vst3-fixtures/plugins \
  xvfb-run -a cargo test --locked vst3_fixture_opens_and_closes -- --nocapture
```

On Windows run the same test without `xvfb-run`.  Then do the by-hand pass
once on a real X11 desktop (`DISPLAY` set; XWayland counts) and once on
Windows with `cargo run --release`: in the effect browser, *Add from path*
to `.vst3-fixtures/plugins/again.vst3` (Shift+Enter adds and opens), or put
the bundles in a standard VST3 folder and rescan.

- Open the editor (double-click the row, or *Editor*) and move its gain:
  the level changes, and RigWerk's panel follows the control.
- Change the value in RigWerk's panel: the editor's control follows.
- Resize if the editor allows it, move and raise the window, click away
  and back; audio keeps running throughout.
- Close it by hand and reopen it: this is the *VSTGUI editor reopened on
  Linux* case, so record it separately.
- Remove the effect with its editor open, restart the bridge with it open,
  and quit RigWerk with it open.

Pass: the window paints and responds, controls follow both ways, audio runs
while it is open, and close, reopen, removal, restart and quit leave no
abort, panic or stuck window.  Any abort is a finding, with a backtrace.
Record the bundle and version, desktop and compositor, GPU driver.

**One real ASIO session.**  This is the case behind the ASIO entry under
Known limits.  On Windows with a real driver, run the ignored hardware
test first; it is the only automated part and plays silence:

```powershell
$env:RIGWERK_IN = "Focusrite USB ASIO"
$env:RIGWERK_OUT = "Focusrite USB ASIO"
$env:RIGWERK_OUT_BACKEND = "ASIO"
cargo test --locked hardware_bridge -- --ignored --nocapture
```

The test asks for 48 kHz and 128 frames (ASIO uses the driver's own
buffer), runs 3 s, prints `state`, the opened rates and step, then
`flow ... ring peak ... dropouts ...`, and stops.  Pass: no error, `Idle`
within 5 s, `frames > 0`, ring peak > 0; record the dropouts count and the
step.  Then the rest in the app:

- Callback timing: the status bar, *Latency* and *Clock* panels show the
  rate and buffer the driver opened.  Pass: `Running`, no *The ASIO output
  stopped responding* row (no callback for 2 s), the ring stays near its
  target and dropouts stay at 0 after the first second.
- Reset delivery: change the buffer size or rate in the ASIO *Driver
  panel* and apply.  Pass: the bridge ends with *The ASIO driver changed
  its sample rate or buffer size and asked for a restart…*, and Start
  opens the new rate and buffer.
- Single-session refusal: press Stop and Start again at once, or start
  while the driver panel is still closing.  Pass: a start that wins before
  the callbacks are released is refused with *ASIO …: The previous ASIO
  session is still shutting down…*, and the next start succeeds.  If the
  window cannot be hit by hand, say so and keep the unit test as the only
  evidence.
- `sampleRateDidChange`: change the interface's clock source, or start at
  a rate the driver reports this for.  Pass: that callback alone does not
  end the run; only a reset request does.

Record the driver and version, interface, rate, buffer, the printed `flow`
line, and which of the four events was seen.

## Known limits

Checked against the code on 2026-11-25: the loudness, effect, NAM, cab,
CLAP log, VST3 unload window, stranded plugin, RT guard, ASIO and drift
entries below still hold.

- **PipeWire force cleanup.**  A force orphaned by a build that wrote the
  old global markers is ignored, not restored, and several dead markers
  that disagree about the previous value are left in place.  Clear
  `clock.force-quantum` by hand:
  `pw-metadata -n settings 0 clock.force-quantum 0`.
- **Loudness.**  Integrated loudness is the last 60 s, not the whole run.
  *Learn* is one-shot.  Learn measures an
  output for 8 s, needs at least 27 absolute-gated 400 ms blocks (about 3 s
  of signal), and writes an output trim of ±12 dB.  There is one match per
  path, measured before the path fader, so it is the same on every output.
  It is matched to a target or to another path with *Match paths*, which
  measures every path for 4 s and proposes a ±24 dB trim.  Muted paths are
  measured too: the meter runs before the mute, so a muted path reads what
  it would play.  Returns are excluded by default because their loudness
  follows their sends; layered paths are handled with the tick boxes.
  Both Learn and Match refuse a reading more than 20 dB below the
  reference, so noise and silence cannot get a full boost.  Both measure
  before the fader, so the fader stays a plain volume control.  There is
  no true-peak meter, and a device with more than eight channels is
  measured on its first eight only.  NAM normalization uses the file's RMS
  figure, not LUFS, and only the last running capture of a Pre or Post
  group is normalized.
- **Dry take.**  It is the input after the In 1 / In 2 switches and before
  the input gain, at the take's rate, so playing it back applies that gain
  once.  A take of the Windows virtual output records it at that output's
  rate, through its resampler, which can differ from the clock output's.
  The inputs it writes are fixed when the take starts; one switched off
  mid-take writes silence.  The copy-path lines go away when the bridge
  restarts.  *Reamp this take* keeps the last dry file.
- **Cabinet IR.**  A cabinet impulse response is truncated to 50 ms at
  rates up to 192 kHz, and to 9600 taps above that.  The first 128 taps
  are direct; the rest is partitioned FFT convolution.
- **Effect limit.**  A path holds at most 32 effects
  (`plugins::MAX_EFFECTS`): the audio side's slot list is allocated once.
  Adding one more is refused with a message; a saved chain longer than
  that is cut to 32 when it is restored, with only a log line, and the
  next save keeps the 32.
- **NAM blocks.**  A path holds at most 16 (`nam::MAX_NAM_BLOCKS`), for
  memory and load time, not as a product rule.  Blocks are ordered among
  themselves and sit before or after the plugin effects — the two places
  the built-in stage always had — not between two effects.  A capture at a
  rate other than the output's does not install.  Running the group at the
  capture's rate needs a resampler around it, whose latency would go into
  path alignment like a plugin's.  A series of two or more captures that
  can be oversampled runs each block at twice the output rate through a
  fixed 2x up/down pair.  An LSTM stack (its recurrence is in samples), a
  Linear capture (its taps are fixed), a WaveNet with a conv head
  (`head_kernel_size` above 1, or a post-stack head with a kernel above 1)
  and a `Sequential` with any of those in it cannot oversample.  Each
  capture's load figure is measured once off the audio thread, at the
  current rate, factor and output step, and is not measured again when
  only the buffer size changes; a block's runtime cost is not measured per
  block.  A reorder dips the touched group to silence for about 20 ms
  instead of crossfading.  The level match between two blocks uses only the files'
  `input_level_dbu`/`output_level_dbu`; without them it is 0 dB.
  Impedance interaction is not modelled, and captures that already include
  a boost or a cabinet double up with a pedal or the Cab row.
- **VSTGUI editor reopened on Linux.**  VSTGUI's X11 run loop closes
  its xcb connection when its last editor closes, without finishing the
  cairo device for it.  If a later editor from the same loaded module
  gets a new connection at the same address, cairo reuses the stale
  device and aborts (`cairo-xcb-screen.c` `_get_screen_index`).  A reload
  opens the new editor before closing the old one, so it never hits
  this; closing an editor by hand and reopening it later still can.
  The fix belongs upstream (`cairo_device_finish` before
  `xcb_disconnect`, as VSTGUI's Wayland path does).
- **VST3 module unload window.**  `Weak::upgrade` in a module entry returns
  `None` as soon as the last `Arc` reaches zero, before that module's `Drop`
  takes the entry lock.  A load that wins the lock in between issues a new
  `ModuleEntry` before the old `ModuleExit` runs, so that exit can follow the
  new load.  SDK versions differ: the pinned 3.8 SDK accepts the second
  entry, so both loads proceed, and older single-handle SDKs refuse it.
  RigWerk loads VST3 only on the UI thread, so parallel test threads are the
  only way to reach it; closing it needs a "dying" flag on the entry.
- **CLAP log.**  `host_log` (`clap/host.rs`) keeps the latest message in a
  fixed 256-byte slot (`try_lock`, no allocation) on whatever thread logs.
  The activity log receives warnings and above, at most one line per plugin
  per second; a burst between two UI frames keeps only its last line, and
  info/debug are dropped.
- **Plugin host contract.**  The seam covers parameters, state and the
  per-frame service.  The editor is still a typed VST3/CLAP path in the
  shared handle (`open_vst3_editor`, `with_clap`) and `has_editor` is a
  load-time flag; restart and latency are handled inside each host's
  `service`, not as capability methods.
- **Stranded plugin.**  A plugin hung in `process` never drops its block
  guard, so a pause forced by a restart or a latency change never goes
  quiet.  The next pause the effect is asked to make fails it with a
  message once it has stayed unquiet for `PAUSE_STRANDED` (two seconds),
  and the pause is no longer driven.  A plugin that hangs before any pause
  was asked for keeps reading as healthy until one is.  Its slot and
  instance are then deliberately leaked for the rest of the process: the
  processor is still inside `process`, so stopping, deactivating or
  destroying it would be a second call under the one that never returned.
  The leaked slot keeps its `ModuleHandle`, so that binary's `deinit` never
  runs again.  Only restarting RigWerk recovers: the hung block keeps the
  bridge from ending, and a start is refused while one lingers, so a bridge
  restart cannot release the device.
- **Deferred slot queue.**  It is still drained on the recorded main thread
  only.  A slot a bridge releases is parked there and waits for the next
  service frame or a restart; a main thread that stops draining for the
  rest of the process leaks it.
- **RT allocation guard.**  The counting allocator and the counts exist
  only under `debug_assertions` (`audio/rt_guard.rs`); in release
  `RtGuard` is a no-op, so a release build carries no automated evidence
  for the no-allocation claim.
- **Stuck drivers.**  A driver that never returns from open or teardown
  leaves a parked bridge thread and an error; RigWerk asks for a restart
  but cannot release the driver.
- **ASIO.**  Callback timing and driver stop and dispose are compile-checked
  only.  Reset delivery and the single-session refusal have Windows unit
  tests, but no real driver runs in them.  `sampleRateDidChange` is ignored
  (some drivers send it during start); only `kAsioResetRequest` ends a
  session.
- **Resampler.**  Content between the output Nyquist and the lower rate
  minus 20 kHz (24–28 kHz for 96→48) is only partly rejected; it folds
  above the audible band.
- **Drift.**  ±500 ppm is a hard ceiling.  The loop settles over tens of
  seconds, so a large offset at start, or a Minimum bridge buffer, can
  have a dropout once before it has learned the offset.  A large bridge buffer cut
  pops the excess, which the resampler turns into a short crossfade.
- **Pitch shifter.**  One mono shifter per path, after *Double*; a
  return has none.  It follows a period from 20 Hz to 1.3 kHz and
  splices in phase with it.  A chord no period fits, or a note above
  1.3 kHz, is spliced out of phase: full chords chorus.  A longer *Delay*
  splices less often and is the remedy for full chords, at the cost of
  latency; single notes and power chords stay at the 4 ms default.
  Between attacks its delay moves away from the *Delay* it reports.  On a
  drop at 4 ms it stays within about ±4 ms of it, but sweeps from 0.25 ms
  over one period below about 130 Hz, and over 30 ms on a ringing chord no
  period fits.  On an up-shift it sweeps well above the *Delay* (a ringing
  chord at +12 and 4 ms about 15–45 ms).  With *Wet* under 100 % the shifted sustain then flams
  against the dry signal, most on an up-shift.
- **Double.**  The stored drift is at most 25 ms, and never so large
  that the copy comes within 5 ms of the dry path.  The time steps only
  at an attack, by at most the drift, and a held note does not move.  Above 192 kHz the delay
  line caps the delay: 60 ms comes out around 32 ms at 384 kHz.  The
  rate menu stops at 96 kHz.  It never runs on a return.

## DSP findings

From a review of the DSP path on 2026-12-05 (the chain in `audio/mixer`
and `audio/path`, the built-in stages, the resampler and the ring).  The
hard parts held up: click-free control changes, latency accounting, the
lock-free model handoff and the drift loop.  The items below are the
exceptions.

- **Dropped settings writes.**  `set_eq`, `set_gate`, `set_compressor`,
  `set_double`, `set_pitch`, `set_cab` and `set_nam` on `PathControls`
  (`audio/path/mod.rs`) write through `if let Ok(.. .lock())`: if the
  audio callback's `try_lock` copy holds the guard at that moment, the
  write and its version bump are lost, and a knob move silently does
  not land.  The setters run on the UI thread, which may block, and the
  callback never blocks while holding the guard, so a plain `lock()`
  closes the window with no deadlock risk and no realtime cost.
- **Gate key history.**  The key line is reset every block while the key
  is *Signal* (`run_front` in `audio/mixer/path.rs`), so switching to
  *Input* leaves the key taps reading silence for the path's latency
  (chain, NAM and shifter).  The envelope dips toward the close
  threshold until the history fills; a signal near the threshold can
  duck briefly.
- **Ramp retargeting.**  `Ramp::set_target` (`audio/mixer/ramp.rs`)
  recomputes the step from the current position, so a target that keeps
  moving gets a fresh window each time and lags proportionally instead
  of converging within one `CONTROL_RAMP_SECONDS`.  Inaudible at UI
  update rates; noted because the module doc says a control change keeps
  its slope, which holds only for an unchanged target.
- **Returns and the Input placements.**  An `Input`-slot compressor and
  a `BeforeEffects` gate also run on a return path, acting on its send
  sum.  Unlike *Double* and the pitch shifter, whose module docs say
  they never run on a return, this is stated nowhere.  If it is
  intended, one doc line in `audio/mixer/path.rs` pins it.

The resampler's transition-band limit is already the **Resampler** bullet
above, so it is not repeated here.
