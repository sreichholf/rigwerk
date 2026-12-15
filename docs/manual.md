# RigWerk manual

The full tour of the app.  For what RigWerk is and how to build it, see the
[README](../README.md).

## The console

The console is the home screen. The signal runs left to right — input,
paths, master, outputs — in either of two views.  *Board* lays each path
out as a row of pedals, with cables from the input's jacks to the outputs.

![The board](screenshots/board.png)

*Mixer* shows the same rig as strips, and every strip ends in a meter and
a fader, so levels line up across the screen.

![The mixer](screenshots/console.png)

**Title bar.** The session menu, bridge start and stop, the estimated
latency, REC, the metronome, the *Mixer* / *Board* view switch, Tuner, Setup
and Mute. The view switch stays on every screen: *Mixer* or *Board* opens
the console there. The dot beside the bridge reads *Stopped*, *Starting…*,
*Running*, *Demo*, *Stopping…* or *Error*.
**Ctrl+Shift+M** mutes the master from any RigWerk window.

**Input.** The device, driver and channel count; In 1 and In 2; the scope, which shows the input before any path or gate and zooms in on a quiet signal (the corner shows how far, e.g. ×8);
and the input gain. A click on the device opens Setup › Input.

**Paths.** Up to four, each with:

- a source: which input channels feed it, in stereo or summed to mono,
  or *Sends* for an effects return (below);
- a chain in signal order: Double and Pitch (neither on a return), the
  compressor when it sits before the EQ, Pre EQ, the gate (when before),
  NAM blocks before the effects, the effects, the compressor when it sits
  after the effects, NAM blocks after them, the cab, the compressor when it
  sits after the cab, the gate (when after), Post EQ.  The
  *Double* and *Pitch* rows are off by default; the LED, or *Turn on* /
  *Turn off* on a right-click, switches them.  The right-click menu also
  removes a built-in stage; *Stages* in the path name menu brings it back
  (off).  The *Double* row shows its
  delay (`20 ms`) or *Off*; the *Pitch* row the shift or *Off*;
  *Hide disabled* / *Show all* in the Paths header hides every stage that is
  off or bypassed in every path, or brings them back; an empty NAM row and
  *+ Add effect* stay so both groups can still be filled;
- its latency and DSP load;
- level, mute and solo, then the pan (`C`, `L40`, `R80`; double-click
  centres it), and a *match* line under the fader when its loudness-match
  trim is not zero.  A click opens the path sheet.

**Effects return.** A path whose source is *Sends* runs its chain on the
other paths' sends instead of the input, so one reverb or delay serves
every path.  Each path fed by the input has a send level to each return,
taken after its own level, mute and solo; set it in either path's sheet.
A return keeps its own map, level and timing on each output like any
path, so per-output mixes still work.  The sends are lined up with each
other, and the return counts as late as the slowest path fed by the
input plus its own effects, whether that path sends or not, so turning a
send on or off never moves the timing.  A return does not send, and it is
solo-safe: soloing a path keeps the return playing, with only the soloed
paths' sends.  It has no solo of its own.  Changing a path's source fades
it out and back in.  The last path fed by the input cannot become a
return.  Layouts leave returns alone.

The dashed column adds an empty path, an effects return, a duplicate
(muted), a duplicate as double, or applies a
starting layout: *Single path*, *Dry L / Wet R*, *Blend clean*, *Dual-amp*,
*Per-device mixes*. A layout only changes routing; your effects stay
where they are. The path name menu renames a path, sets its colour, shows
or hides the built-in stages under *Stages*, duplicates it (muted) or as a
double (below) and removes it; path outputs (L, R) are in the path sheet.

![Four paths](screenshots/console-4-paths.png)

**Master.** One level and one mute for the sum of all paths.

**Outputs.** The clock output first, then up to four extra outputs. An
output shows which paths play on it (one dot per path), its metronome
switch, its buffer, a limiter reduction bar, short-term loudness, one
meter per channel, and its level and mute. A small *trim* line under the
fader shows
the output trim when it is not zero; a click opens the output sheet.
*Learn* measures an output for eight seconds and saves that trim, which
hits a delivery level on this output. The trim can also be dragged by
hand. Nothing moves on its own: the level only changes when a capture
loads, the player presses *Learn*, or drags the trim. The dashed column
adds another device, or the virtual output: on Windows that is VB-Cable,
on PipeWire it is RigWerk Out. An extra output that fails stays silent and
is retried; the clock output keeps playing.

**Match paths.** A path's loudness compared with the other paths is the
same on every output, so the match is one trim per path, not one per
output. *Match paths* at the right of the *Paths* header measures every
path on its own at once; with only one path there is nothing to match, so
the button is hidden. Pick a target (default −18 LUFS) or one path as
the reference; choose *Apply* and the ticked trims ramp in together.
Every path is measured, muted or not: the meter sits before the mute and
the fader, so a muted path reads what it would play. Paths without a
usable reading, or more than 20 dB under the reference, are unticked with
the reason, and returns are unticked because they follow their sends.
Changing the paths or the reference clears the measurement; a reference
with no usable reading clears the table instead of proposing trims.
A *match* line under a path's fader shows its trim; a click opens the path
sheet, where the same trim can be dragged. With one path, both the header
button and the path sheet link are hidden.

At the 1280 × 720 minimum the strips get denser, and the paths group
scrolls sideways when not all four fit. Everything a narrow step hides
stays in that item's sheet.

![The console at the minimum size](screenshots/console-1280x720.png)

**Status bar.** Drivers and rates, buffer sizes, the estimated and the
measured latency, drift, dropouts, total DSP load, and the newest log line
for five seconds. On the right, the issue count opens the issues drawer and
*Log* opens diagnostics. A click on the drivers, rates, buffers or latency
opens Setup at that section.

**Metronome.** Tempo (40–240 BPM), rhythm (4/4, 3/4, 6/8, 7/8 and other
common bars, with an accented downbeat) and click level. Each output picks
the channels the click plays on, so it can go to your headphones only. The
click is not part of the path mix, the scope or the meters, it keeps
ticking when the rig is muted, and it stops while the tuner mutes the
outputs. It always starts stopped.

**The bridge buffer.** When the input and the clock output run on different
clocks, RigWerk converts between them and holds a little audio in between:
the bridge buffer. It is *Auto*, *Minimum* or *Fixed* in Setup › Clock.
*Auto* grows after a dropout; *Fixed* sets the size in milliseconds. On a
single PipeWire graph clock nothing has to be held, and RigWerk says so.
The status bar shows drift and dropouts while the bridge runs.

**Keeping paths in time.** Effects such as amp sims and lookahead limiters
add delay. When two paths with different delays play on one output they
sound hollow (comb filtering), so RigWerk delays the faster paths to match
the slowest one there. Each output can turn this off when nothing is
summed on it, and each path has its own level, polarity and a small timing
trim per output. Paths are lined up within one output, not between
outputs, and only for delays up to about 0.7 s. A path cannot feed another
path, except through the sends to an effects return; duplicate it
instead.

## Sheets, drawers and diagnostics

Click a stage in a chain, a path name or an output to edit it in a sheet at
the bottom of the console. A sheet covers one thing at a time: double,
pitch, EQ, gate, NAM, cab, effect, path, output or scope. It can be resized
from its top edge and moves through the chain with *‹ previous* and
*next ›*. Esc closes it. The title bar and status bar keep working while it is open,
and each strip shows a thin meter.
Double-click a slider to put it back to its default: the stage's or the
effect's own, 0 dB for a send, or zero on a range that runs either side of it.

- **Double** plays the path late, a little early or late on each attack, so a
  copy of a path panned against the original sounds like a second take.
  - *On* / *Off* in the header; it has no bypass.  *Delay* 5–60 ms
    (default 20 ms): short sounds tight, long like a separate take.
    *Drift* 0–25 ms (default 2 ms): how far an attack may land early or
    late.  The copy stays at least 5 ms behind the dry path, so a short
    delay allows less.  The delay holds still between attacks.
    Changing *Delay* crossfades to the new time.  *Reset* restores delay
    and drift; *On* / *Off* stays.
  - Its delay is not latency: the other paths do not wait for it.
  - *Duplicate as double*, in the path name menu, the path sheet or the
    dashed column, copies the path unmuted with *Double* on.  A centred
    original goes to L80 and the copy to R80; a panned one keeps its pan
    and the copy takes the mirror.  Then give the copy a different
    capture, gain or EQ: a double is a second chain.  With the same chain
    it is just a delay.
  - A return has no *Double*, and cannot be duplicated as one.
- **Pitch** shifts the whole guitar, all strings at once.
  - *On* / *Off* in the header.  *Off* (the default) takes the stage and
    its latency out of the chain.
  - *Semitones* −12 to +12, with − and + beside the slider; *Cents* −50 to
    +50; *Wet* 0–100 % (default 100 %).  Below 100 % the dry signal plays
    with the shifted one, e.g. to double a note an octave down.  At 0 % it
    plays only the delayed dry signal and still adds its latency; *Off* is
    the setting that removes both.
  - *Delay* 4–40 ms (default 4 ms): shorter for single notes and power
    chords, longer for full chords (smoother: the splices sit further
    apart, so every note sounds that much later).  It is the latency the
    path reports and the alignment uses; the shifter's read delay still
    moves around it between attacks (most on low notes and chords).  A
    drag applies when you let go; each change dips the path for a moment
    and the other paths on its outputs re-align.
  - *Engine*: *Tight* (the default) is the delay-line shifter above.
    *Spectral* keeps full chords clean; attacks soften and arrive a
    little later.  Its *Mode* replaces *Delay*:
    - *Ultrafast* (about 5 ms): the quickest feel and the cleanest stops,
      for fast riffs and palm-mutes; low held notes waver a little.
    - *Balanced* (about 11 ms, the default): steady low notes and chords
      with tight palm-mutes.
    - *Sustain* (about 21 ms): the steadiest held notes and chords, for
      pads and octave-down drones; palm-mutes and fast riffs blur.

    Hovering a mode shows how it rates on held notes, palm-mutes and
    feel; the chosen mode's use stays under the controls.  A save from an
    older build loads *Fast* as *Ultrafast*, *Quality* as *Balanced* and
    *Ultra* as *Sustain*.  Changing the engine or the mode dips the path
    like switching on.
  - *Reset* restores shift, wet, delay, engine and mode; *On* / *Off*
    stays.
  - The stage plays (L + R) / 2 on both sides, so a path that carries
    only one side comes out 6 dB quieter.  Both sides are written, so it
    also fills a path side switched off before the chain.
  - Turning it on or off changes the path's latency: the path plays dry
    while the state warms (about 80 ms), dips for a moment and then plays
    shifted; the other paths on its outputs re-align.
  - A return has no *Pitch*.  The tuner listens to the input, so it shows
    the unshifted pitch.
- **EQ** has five bands (low shelf, three bells, high shelf) with a curve
  and a band table, and a *Flat* button.
- **Gate** has threshold, range, hysteresis, attack, release and hold, a
  reduction meter, a position before the effects or after the cab, and
  what it listens to: the *Gated signal*, or the *Dry input* before the chain,
  lined up with the effects' latency.  Keyed on the dry input, a gate
  after a high-gain amp is not held open by the amp's own noise; set its
  threshold for the guitar's level.
- **Compressor** has threshold, ratio, attack, release, knee and makeup, a
  reduction meter, and a position before the pre EQ, after the effects or
  after the cab (there it sits before the gate).  It is causal and adds no
  latency, so the first transient can pass at the previous gain.
- The gate's and the compressor's positions are named by the row next to
  them on the effects' side: *Before the pre EQ*, *Before NAM*, *After
  effects*, *After the cab*.  A stage you removed is never named; the
  label names the next row the path still shows, or *At the input* / *At
  the output*.
- **NAM** edits one block: a Neural Amp Modeler `.nam` capture from the
  models folder, *Before effects* / *After effects*, input and output
  trims, *Auto level*, *Normalize*, and a width dial for slimmable
  captures.  The list and the loaded block name each capture's kind:
  *A1 Standard*, *A1 Lite*, *A1 Feather* or *A1 Nano* for the trainer's
  presets, *A1* for another A1 WaveNet, *A2*, *LSTM*, *Linear* for an
  impulse response, or *Sequential* for a chain.  Blocks stack, e.g. a drive
  pedal into an amp, up to 16 per
  path; the fifth asks once.  Each row shows its measured DSP load.
  *Auto level* matches a block to the one before it when both files carry
  calibration levels.  *Normalize* uses the file's RMS loudness figure,
  not LUFS, and only the last running capture of the before/after group
  applies it.  When the DSP alarm is up, the sheet points at the heaviest
  blocks.
- **Cab** loads a `.wav` impulse response from a folder, with level, low
  and high cut and polarity.  It sits after the effects and the NAM
  blocks, and adds no latency.
- **Effect** has on/bypass, wet, latency, state, its controls, *Editor*,
  *Reset to defaults* and *Remove*.
- **Path** has name, colour, source (*Input* or *Sends*), its sends (to
  each return, or on a return from each path), path outputs (which of the
  path's L and R play at all, before any output), level, *Pan*, mute,
  solo, and
  *Match*: a drag value in dB (±24) with *Clear* and a *Match paths…* link.
  The match is applied before the path fader, so the fader stays your own
  balance.  On each output it plays on, the sheet shows its latency only;
  *Duplicate (muted)*, *Duplicate as double*, layouts and remove are
  below.
  - *Pan* places the path between left and right on every output, its
    sends included.  It keeps the centre level and the power across the
    sweep; on a stereo path it is a balance.
- **Output** has the loudness readings, target, *Output trim* (a drag value
  in dB, ±12, or *Learn*), *Clear* and *Reset*, with a note saying whether
  the trim was learned (and at what loudness), set by hand, or absent;
  nothing moves on its own.  *Reset* clears the readings only.  The channel
  map grid and its presets, the metronome channels,
  *Channels nothing plays* (mono copy or silent), and per path the level
  here, polarity, trim and when it arrives. The alignment switch
  and the bridge buffer of an extra output are here too.
- **Scope** shows input and output overlaid, with the peaks and the sample
  count.

![The double sheet](screenshots/double-sheet.png)

![The pitch sheet](screenshots/pitch-sheet.png)

![The EQ sheet](screenshots/eq-sheet.png)

![The NAM sheet](screenshots/nam-sheet.png)

![The cab sheet](screenshots/cab-sheet.png)

![The output sheet](screenshots/output-sheet.png)

The effects group opens the **effect browser** from its dashed *+ Add
effect* row, or from an empty chain, and the browser lists VST3, CLAP and
LV2 effects found in the standard folders. `CLAP_PATH` or
`RIGWERK_CLAP_PATH` adds CLAP folders; `LV2_PATH` replaces the default
LV2 folders and `RIGWERK_LV2_PATH` adds another. LV2 effects use RigWerk's
parameter panel: phase 1 does not open their X11 or Windows UIs.
Search by name, maker, format or category; a prefix match ranks first,
then favourites. *Recent* is a filter chip, not a ranking. ↑/↓ chooses,
Enter adds, Shift+Enter adds and opens the editor. *Add from path* and
*Rescan* are in the footer. Adding, removing or reordering effects does
not stall the audio.

![The effect browser](screenshots/browser.png)

The **issues drawer** opens from the status bar count. Each row says what
is wrong, what to do and where: *Show* closes the drawer and selects the
thing the issue points at, in the console or in Setup. Warnings that allow
it can be dismissed. A bridge that does not start, or that an error stops,
opens a window with the reason. A start that failed offers *Open Setup* and
*Open diagnostics*; a stopped bridge offers *Rescan* and *Open Setup* after
a lost device, *Open diagnostics* after a failed callback, or *Open Setup*
and *Open diagnostics* after another engine error. *Dismiss* closes the
window and leaves the row in the drawer.
A DSP overload raises a banner under the title bar until it clears or is
dismissed, and a device that went away while no bridge ran shows the same
banner with *Rescan* and *Open Setup*.

The **diagnostics sheet** opens from *Log*. Its tabs are the activity log
(newest first; Copy and Export write it oldest first), performance (DSP
load per path and for the callback, skipped buffers, reset), the latency estimate
and the measurement's conditions, the scan notes, and the engine status
with the last error.

**Measure latency.** From Setup › Latency, *Measure latency…* plays a short
test click through a cable from the output back into the input, or through
a microphone in front of the speaker, and times its return. The clock
output is muted for the whole capture, not only while the click plays. The
result is a measurement; the estimate beside it is not. A stored result is
marked stale, with the reason, when the input, output, rate, buffer or
output mode changes.

## Tuner

The tuner is a full screen: *Tuner* in the title bar, or **Ctrl+T**; Esc,
Ctrl+T or *Mixer* / *Board* goes back. It shows the note very large, its
octave, the target
and the heard frequency, a needle over ±50 cents, or a strobe of three
discs seen from the front. Flat slides the discs left and sharp slides
them right. With All strings either display is one face per string,
fitted to the row so a resize keeps them on the screen, with the string
and its cents above the gauge. Level and confidence run underneath.

Pick Chromatic, or one of the 20 tunings (6, 7 and 8-string guitar; 4, 5
and 6-string bass). A tuning shows one cell per string with its note,
target frequency, cents and a mark, and reads every string from a single
strum. The large note follows the sounding string furthest from its
target, or the one you pin. The bottom bar sets the
tuning, A4, the in-tune tolerance (±3, ±5 or ±10 cents), the input
channel (L, R or Sum), *Listen* (single note or all strings), *Mute while
tuning* and the display (needle or strobe).

*Mute while tuning* silences the outputs and the metronome while the tuner
is open. Without a running bridge the tuner asks you to start it.

![The tuner](screenshots/tuner.png)

## Setup

Setup is one scrolling screen: **Ctrl+,** or *Setup*. *Done*, *Mixer* or
*Board* returns to the console.

![Setup](screenshots/setup.png)

On the left are the devices. **Input** lists direct drivers (ASIO,
PipeWire, ALSA `hw:`) and system ones (WASAPI, DirectSound, MME,
PulseAudio), with *In use* and *Demo device* marks, then its rate, buffer
size and the driver line, and *Driver panel* when it is ASIO. **Clock
output** has the same list, rate (*Match input* or a rate), buffer size and
output mode: *Standard* or *Low latency* on Linux, *Shared*, *Shared,
smallest buffer* or *Exclusive* on WASAPI. When the input and the clock
output use the same ASIO driver, the output has no rate and buffer of its
own: they are the input's, and a note says so. ASIO, DirectSound and MME
have no output mode; an ASIO clock output has *Driver panel* too. *Rescan
devices*, the PipeWire graph line and the driver note for this platform
sit at the bottom. On Windows the ASIO4ALL conflict warning shows here.

On the right:

- **Latency**: the estimate as a large number with its parts (*In*,
  *Bridge buffer*, *Chain*, *Out*, *After RigWerk*, *Alignment*), then the
  measured loopback with its rates, buffers, mode and age, and *Measure
  latency…*. The estimate covers the clock output's slowest audible path,
  alignment included.
- **Clock**: drift, *Drift correction*, the bridge buffer and dropouts.
- **Start**: *Start the bridge when RigWerk opens*.
- **Appearance**: theme *System*, *Dark* or *Light*, language *English*,
  *Deutsch* or *Español*, and size 80–120 %.
  *System* follows the desktop's setting, with dark as the fallback.  The
  language applies at once and is named in itself.
  **Ctrl++**, **Ctrl+−** and **Ctrl+0** change the size from any screen.
- **Effects**: whether a double-click opens the *Editor* or the
  *Controls*, the plugin folders that are scanned, and *Rescan plugins*.
- **Recordings**: the folder takes are written to.
- **Help**: the setup guide for this platform, as collapsible sections,
  and *About*.

![The console in the light theme](screenshots/console-light.png)

## Sessions and recordings

A session stores the devices, rates, buffers, paths, effects, outputs and
the bridge buffer under a name. The session menu in the title bar lists
saved sessions with their rate, buffer and latency. *Save* (**Ctrl+S**)
updates the current name or adds it; *Save as new session*
(**Ctrl+Shift+S**) adds one under a new name; *Rename* and *Delete* are
there too, and *Start new session* names the current setup the first
unused *Untitled session* name without changing it. When the setup differs
from the saved session of that name, the menu shows *edited*, and loading
over it needs a second click. Loading replaces the setup and reopens the
devices. It leaves the metronome and each output's click channels alone.

**REC** records the clock output, or on Windows the virtual output when
there is one, after its level, limiter and mute, to a WAV file named after
the session. Writing happens on its own thread, so a slow disk does not
cause dropouts. The button shows the elapsed time; its menu shows the lost
samples and the path of the last take. A take ends when its recorded
output is changed, switched off or lost, keeping the file written so far.
The folder is set in Setup › Recordings and
defaults to `Recordings` in your home folder.

**Dry take and reamping.** Tick *Also record the dry input* in the REC
menu and each take gets a second file beside it, `<take name> dry.wav`:
the input channels that reach the paths (In 1, In 2 or both), as you
played them, before the input gain and any path, lined up sample for
sample with the take. A mono file input has In 1 only, even with In 2
enabled. The menu names the channels it will write, and the last-take
line lists both files.

With In 1 and In 2 both off, the menu reads `Dry input: none (In 1 and
In 2 are off)` and no dry file is written.

To play a dry take back through the paths, pick *Reamp this take* in the
REC menu once the take has finished. The input strip switches to *File*,
loads the dry file and waits at `0:00`; press REC and the file starts
with the take, so the new take lines up with the old one: sample for
sample on a PipeWire duplex graph, or when the bridge runs without drift
correction at one rate. With drift correction on two devices, the start
is within half a sample and the take then follows the clocks' drift.
While on *File* you can also play, pause, loop and seek it, open any WAV
(*Open file…*), and dial a tone without playing. The input device stays
open as the clock, so the file plays only while the bridge runs; the
paths hear the file only, and the tuner still listens to the device. A
file at another rate is resampled to the rate
the paths run at, and the strip marks it `· resampled`. At its end it
stops; switch back to *Device* on the input
strip or the board's input card. A session does not remember *File*:
loading one starts on the device.

## Keys

| Key | Does |
| --- | --- |
| Ctrl+Shift+M | Mute or unmute the master |
| Ctrl+T | Tuner, and back |
| Ctrl+, | Setup |
| Ctrl+S / Ctrl+Shift+S | Save session / save as new session |
| Ctrl+F | The effect browser for the selected path |
| Ctrl++ / Ctrl+− / Ctrl+0 | Size up, down, 100 % |
| Alt+↑ / Alt+↓ | Move the focused effect or NAM block |
| Ctrl+Enter | Open the focused effect's editor |
| Esc | Close the innermost popup, measure window, drawer, sheet or the tuner |

