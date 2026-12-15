# UI spec

The layout spec and glossary for the console, the tuner and the setup screen.
It is live: it describes the build in the present tense, and the glossary test
in `src/tests.rs` mirrors section 2.1.  A decision that is not built yet lives
in `docs/open-items.md` until the PR that lands it.

Mockups: the "RigWerk UI concept" canvas (boards 1-7), and
`docs/board-preview.html` for the console's board view.  Where a mockup and
this file disagree, this file wins.

Contents: [principles](#1-principles) · [words](#2-ubiquitous-language) ·
[screens](#3-screens) · [components](#4-components) · [scaling](#5-scaling) ·
[sheets and drawers](#6-sheets-and-drawers) · [theme](#7-theme) ·
[keyboard](#8-keyboard) · [layout and tests](#9-code-layout).

## 1. Principles

1. **The signal is the interface.**  The home screen shows the path the
   sound takes, left to right, with live meters on every strip.  Settings
   open where the thing they change is drawn.
2. **One name per thing** (§2).  The same word in the UI, the docs and the
   code.
3. **Three intensities, one meaning each.**  The accent marks the main bridge
   action and engaged states such as running, selected, armed, muted and
   soloed.  Path colours identify paths.  Copper is the accent.  Yellow marks
   warnings.  Red marks an error, a clip or a recording.  Warnings and errors
   always come with an icon or a word.
4. **Measurements over decoration.**  Numbers that change use the mono face.
   An estimate and a measurement are never shown as one value.
5. **No prose on the surface.**  No page taglines and no inline
   explanations.  Hover text explains; the setup guide teaches.
6. **Nothing modal while the bridge plays** except the measure-latency
   window.  Destructive actions (remove a path, effect, NAM block or extra
   output, delete a session, load a session over unsaved edits) use a
   two-click inline confirm; any other press or Esc cancels the armed
   click, and no destructive action is on a key (§8).
7. **Desk first.**  Mouse and keyboard.  Designed at 1440 × 900 points; it
   must work down to the minimum window, 1280 × 720 points.
8. **Stillness except for data.**  A screen, sheet or drawer appears and
   disappears at once; meters, the scope and the strobe are what move.
   Input never waits for an animation.

## 2. Ubiquitous language

The glossary is binding for UI text, hover text, issue text, log lines,
README, docs and new code.  Words in the "Never in the UI" column may stay
inside platform code where they are the platform's own term (`quantum` in
the PipeWire module, `period` in ALSA), but never in a string a person
reads.

### 2.1 Glossary

| Term | Meaning | Never in the UI |
|---|---|---|
| **Bridge** | RigWerk running: the input, the paths and the outputs.  You start and stop it. | Live Bridge, Linking, "bridge live" |
| **Input** | The device RigWerk listens to.  Its channels are *In 1* and *In 2*. | capture, IN CLOCK |
| **File input** | A WAV played into the paths in place of the input.  The input device stays open as the clock. | reamp track |
| **Input gain** | The input's level in dB.  *Gain* alone is only an EQ band's boost or cut. | input level |
| **Output** | Any device RigWerk plays on. | endpoint, sink |
| **Clock output** | The output whose callback runs the paths.  Exactly one. | clock device, OUT CLOCK |
| **Extra output** | An output that plays the master as well: on its own clock with its own bridge buffer, or, on PipeWire, in the same graph with none. | follower, "also playing on" |
| **Virtual output** | An extra output other apps record from: *RigWerk Out* on PipeWire, VB-Cable on Windows. | publish, published, endpoint |
| **Path** | One of up to four parallel chains from the input to the outputs. | layer, signal path |
| **Source** | Which input channels feed a path, and whether it is *Stereo* or *Mono*. | routes, layer 1, mono sum |
| **Path outputs** | Whether a path's L and R play at all (*L*, *R*), before any output. | OUT 1 / OUT 2 (for this) |
| **Chain** | A path's stages, in the order the sound passes them. | signal chain, rack |
| **Stage** | One step of a chain: *Double*, *Pitch*, *Compressor* (the row reads *Comp*), *Pre EQ*, *Amp*, an effect, *Cab*, *Gate*, *Post EQ*.  A hidden stage has no row and is off. | slot, block |
| **Double** | The stage that plays a path late and steps that time at each attack, first in an input path's chain; a return has none.  *On* or *Off*.  Its delay is not latency: the other paths do not wait for it.  *Duplicate as double* makes a copy with it on, panned against the original. | doubler |
| **Pitch** | The built-in pitch shifter, after *Double*; a return has none.  *On* or *Off*: off takes it and its latency out of the chain.  Low latency, for single notes and power chords; full chords chorus. | harmonizer, Mix (for its wet) |
| **Delay** | *Pitch*'s reported latency and the wait it plays at, 4–40 ms: shorter for single notes and power chords, longer for full chords (the splices sit further apart).  The read delay still moves around it.  On the *Double* sheet, how late the path plays, 5–60 ms, not latency.  Never an echo. | splice, lookahead |
| **Effect** | A VST3, CLAP or LV2 plugin placed in a chain. | insert, plug |
| **Plugin** | The installed VST3, CLAP or LV2 file: the format, the scan, the plugin's own window. | (kept) |
| **Editor** | The window a plugin draws itself. | plugin interface, own editor |
| **Controls** | RigWerk's list of an effect's parameters. | parameters, plugin controls |
| **Wet** | How much of an effect's or the pitch shifter's output is mixed with the dry signal, 0–100 %. | mix (for an effect) |
| **Bypass** | A stage in use passes the sound unchanged and keeps its latency.  *Bypass all* does that for every effect on a path.  *Double* and *Pitch* have *On* and *Off* and no bypass. | BYP, FX |
| **Master** | The sum of all paths, with one level and one mute, before the outputs. | Output stage, MIX, master mix |
| **Level** | A fader's value in dB: path, master, output, and a path's level on one output. | volume, LEVEL HERE |
| **Pan** | Where a path sits between left and right, on every output it plays on; its sends follow it.  Constant power, the centre unchanged; on a stereo path, a balance. | (kept) |
| **Channel map** | Which path channels play on which output channels. | routing (noun), layer 2, map |
| **Map preset** | A button that fills one path's channel map: *Out 1/2*, *Out 3/4*, *Out 1/2 + 3/4*, *Mono to all*, *Swap L/R*, *Clear*. | Stereo (for this), preset (alone) |
| **Channels nothing plays** | What an output's unmapped channels play: *Mono copy* or *Silent*. | Unused channels |
| **Align** | Every path on one output waits for the slowest path there. | alignment layer |
| **Trim** | A per-path delay on one output, ±5 ms, on top of the alignment. | (kept) |
| **Polarity** | Flips a path's sign on one output. | phase |
| **Buffer size** | Samples a driver hands over per callback: the input's, the clock output's, an extra output's, the PipeWire graph's. | block, period, step, quantum, chunk |
| **Bridge buffer** | Audio RigWerk holds between two clocks so neither side runs dry.  In ms.  Modes: *Auto*, *Minimum*, *Fixed*. | cushion, ring, ring fill, safety buffer |
| **Output mode** | How the clock output opens its device.  Linux: *Standard* or *Low latency*.  Windows WASAPI: *Shared*, *Shared, smallest buffer*, *Exclusive*.  ASIO, DirectSound and MME have none. | REAL-style, REAL |
| **Dropout** | An audible gap: an output or a bridge buffer ran dry. | underrun, xrun, drop, ran dry |
| **Lost samples** | Audio a take could not write in time. | overrun |
| **Drift** | How far two clocks run apart, in ppm.  *Drift correction* holds it.  On the *Double* sheet, how far an attack may land early or late, 0–25 ms. | (kept) |
| **Latency** | Time from the input to an output.  Always *estimated* or *measured*. | PATH, HEARD, US · AFTER, budget |
| **Measure latency** | Plays a test click through a loopback and times its return. | calibration |
| **Test click** | The sound *Measure latency* plays. | (click, alone) |
| **Metronome** | Tempo, rhythm and level.  Its sound is the *metronome click*.  Each output picks the channels it plays on. | beat, click (alone) |
| **Limiter** | The safety limiter on every output, holding −1 dBFS.  Its meter shows *reduction*. | (kept) |
| **DSP load** | The share of the buffer time a path's chain takes; in total, the callback row's. | DSP time, % of quantum |
| **Session** | A saved setup: devices, paths, effects, outputs. | patch, preset |
| **Layout** | A starting arrangement of paths and channel maps, applied to the current setup: *Single path*, *Dry L / Wet R*, *Blend clean*, *Dual amp*, *Per-output mixes*. | START FROM, card |
| **Take** | One recording file.  It is named after the session. | (kept) |
| **Dry take** | The input as played, before the input gain and any path, recorded with a take.  *Reamp* is only the menu verb (*Reamp this take*). | DI (for this) |
| **Demo device** | A built-in stand-in device used without hardware. | preview |
| **Issue** | Something that needs attention: an *error* (something is broken) or a *warning*. | (kept) |
| **Driver panel** | An ASIO driver's own settings window. | Panel |
| **Scope zoom** | How far the input strip's scope magnifies a quiet input, *×2* to *×32* in its corner.  Display only: the meters and the scope sheet keep the true level. | auto gain |
| **Sheet** | The editor over the bottom of the console. | inspector |
| **Drawer** | The list over the right of the console: the effect browser and the issues. | panel |

### 2.2 Units and formats

- Levels: `−4.0 dB`, one decimal, the real minus sign `−`.  Unity reads
  `0.0 dB` on faders.  Off is `−∞`.
- Times: one decimal below 10 ms (`1.3 ms`), none from 10 ms (`13 ms`);
  trims two decimals (`+0.25 ms`).
- Pan: `C` at the centre, else the side and hundredths of it: `L40`,
  `R80`.
- Buffer sizes: `64 samples` in settings, `64 smp` in the status bar.
- Rates: `48 kHz`, `44.1 kHz` (`rate_label` in `app/settings` prints them
  this way).  Drift `+0.4 ppm`.  DSP load `61 %`.
- Sentence case everywhere.  Upper case only for channel numbers inside a
  grid header.
- The numbers above keep their format in every interface language; only
  the words around them are translated.

## 3. Screens

Three screens and two overlays.  No sidebar.

```
┌ Title bar ──────────────────────────────────────────────────────────────┐
│ RigWerk │ Session ▾  ·  ● Running [Stop bridge]  ≈ 7.6 ms  ·  ● REC  ♩ 96 4/4  Mixer Board  Tuner │ Setup  Mute │
├─────────────────────────────────────────────────────────────────────────┤
│ (Error banner, only while an overload error is open)                      │
├─────────────────────────────────────────────────────────────────────────┤
│   Screen: Console | Tuner | Setup                ┌ Drawer (right) ┐     │
│   ┌ Sheet (bottom, over the console) ┐                                   │
├─────────────────────────────────────────────────────────────────────────┤
│ Status bar                                                                │
└─────────────────────────────────────────────────────────────────────────┘
```

### 3.1 Title bar (52 pt)

Left to right:

- **RigWerk**, the wordmark alone.  A click opens *About*.
- **Session menu**: the session name, then *edited* when the setup differs
  from the saved session of that name.  Actions, in `app/sessions.rs`, which
  matches sessions by name:
  - the list of saved sessions with rates, buffer and latency.  The open
    session shows the live estimate; the other rows show buffers only, and
    their hover says so.  Picking one loads it, which replaces the setup
    and reopens the devices.
    While the current setup is *edited*, loading needs a second click
    (*Load and lose changes*);
  - *Save* (Ctrl+S): update the saved session with the current name, or add
    it if there is none;
  - *Save as new session* (Ctrl+Shift+S): an inline name field prefilled
    with the first unused name; an existing name is refused and the field
    stays open;
  - *Rename*: an inline field; renames the saved entry and the
    current name;
  - *Start new session*: it names the current setup the first unused
    *Untitled session* name and changes nothing else;
  - per session *Delete*, with a two-click confirm.
  - *edited* compares the fields a session stores (devices, rates,
    buffers, paths, effects, outputs); `RigWerkApp::session_edited`.
    The metronome and each output's click channels are not stored.
  - A session does not store the file input: loading one starts on
    *Device*, and switching to *File* does not make it *edited*.
  - The session name also names takes (`app/record.rs`).
- **Bridge state**: a dot and *Stopped*, *Starting…*, *Running*, *Demo*
  (demo devices), *Stopping…* or *Error*, then *Start bridge* in solid copper
  or *Stop bridge* with a tinted fill and copper border.  Both labels share
  the same button width.
- **Latency**: `≈ 7.6 ms`, the estimate defined in §3.5.  Hover lists each
  path on the clock output, and the measured latency when there is one.
- **REC**: start and stop a take, with the elapsed time and lost samples.
  The arrow opens: what is recorded (the clock output, or on Windows the
  virtual output when there is one:
  `app::record::record_source`), *Record the metronome and test clicks*,
  *Also record the dry input*, and the last take's path,
  selectable to copy.
  - *Also record the dry input* is a preference (`#[serde(default)]`).  It
    writes the input channels that reach the paths to `<take name>
    dry.wav` beside the take: same first frame, same length, mono when
    only one channel reaches the paths.  A mono file input has In 1 only,
    even with *In 2* on, so its dry file is `In 1 (mono)`.  The line under
    it names them: `Dry input: In 1 (mono)`, `Dry input: In 1 + In 2`, or
    `Dry input: none (In 1 and In 2 are off)`, when no dry file is
    written.  The writer thread in `audio::record` opens both files.
  - The last-take line lists both files, each selectable to copy.
  - *Reamp this take*, once a take with a dry file has finished and
    while that file is on disk: the input switches to *File*, loads that
    file and parks at `0:00`.  It is hidden while a take runs.  The app
    keeps the last dry take for the rest of its run, so a bridge restart
    does not lose it; it is not saved.
  - With the file input stopped, REC starts the file from its position
    (`0:00` after the end), so the take lines up with the dry file.  The
    take holds its first frame until the clock output plays the file's
    first sample: sample for sample on a PipeWire duplex graph and on a
    bridge that runs 1:1 (drift off, one rate); through the drift
    resampler it starts within half a sample and then follows the drift.
    A file at another rate lines up as the reader resampled it.  REC
    while the file plays records from there.
- **Metronome**: tempo, rhythm, and the beat number with the downbeat in the
  accent while it runs.  A click starts or stops it; the arrow
  opens tempo (40–240 BPM), rhythm and level.
- **Mixer / Board**: the console body (§3.3), on every screen.  Clicking
  either opens the console with that body, so Tuner and Setup are left
  directly instead of with Esc or a second click on their button.  *Mixer*
  is the default.
- **Tuner** (Ctrl+T).
- **Setup** (Ctrl+,).
- **Mute**: mutes the master (Ctrl+Shift+M).  While muted it is filled with
  the accent and reads *Muted*.

The wordmark and session sit to the left of the transport, with a thin rule
between them.  *Mixer*, *Board*, *Tuner* and *Setup* sit together on the
right, with a copper underline on the current view.  Left and right arrows
switch views while the group has keyboard focus.  A second rule separates
the views from *Mute*.

The session label is capped: a name that does not fit ends in an ellipsis.  When
the bar is too narrow for everything, the beat number goes first, then the
latency readout.  The bridge button, *Mixer*, *Board*, *Tuner*, *Setup* and *Mute*
never drop.

The bar carries the three a performer watches — bridge state, latency and
recording — and the transport controls beside them.  Every other reading is
the status bar's (§3.2).

### 3.2 Status bar (30 pt)

Mono, left to right:

- drivers and rates, input then clock output: `ASIO → WASAPI · 48 → 44.1
  kHz`, or `PipeWire · 48 kHz` when they are the same.  On the file input
 : `File → PipeWire · 48 kHz`, the clock output after the arrow.  While the
  bridge starts or runs, a rate the driver has not reported reads `…`
  (`48 → … kHz`, or `… → … kHz` when neither is known), so a reading is
  never replaced by the request;
- buffer sizes: `64 / 128 smp`, or one value when equal; a size the driver
  has not reported reads `…` (`64 / … smp`, or `… / … smp` when neither is
  known), with the same rule in the output sheet;
- `Estimated 7.6 ms`, `Measured 8.9 ms` (*not measured*, or *stale* with
  the reason on hover);
- drift;
- dropouts: the total, each output on hover;
- total DSP load;
- for five seconds after it arrives, the newest log line;
- on the right, the issue count (*2 warnings*, *1 error*) and *Log ▴*.

The issue count opens the issues drawer (§6.4).  *Log* opens the
diagnostics sheet (§6.5).  Clicking the drivers, rates, buffers or latency
opens Setup at that section.  The status bar stays on every screen.

### 3.3 Console

The home screen (boards 1, 6).  A *Mixer* / *Board* control in the title bar,
on every screen, switches the body between the mixer and the board below and
returns to the console when Tuner or Setup is open.  *Mixer* is the default;
the choice is remembered (`console_board`, `#[serde(default)]`).
`RIGWERK_PAGE=board` opens the console on the board; a screenshot run that
does not set it takes the mixer.

The Paths header carries a global *Hide disabled* / *Show all* view choice.
Hiding removes every stage that
is off or bypassed from every path, in the mixer and on the board, until
*Show all* brings them back.  The empty NAM add row and *+ Add effect*
stay, so both groups can still be filled.  It is stored as `hide_disabled`,
`#[serde(default)]`.

Groups in a row, each with a small label:
**Input**, **Paths · n of 4**, **Master**, **Outputs**.  Strips inside a
group are separated by 1 pt lines.  A dashed *add* column (32 pt) follows
Paths and Outputs.  At the limit it stays, disabled, with the reason on
hover (*Four paths is the most RigWerk runs.*, *Four extra outputs is the
maximum for now*, *A removed path is still fading out. Try again in a
moment.*).  The Paths add column opens *Empty
path*, *Effects return*, *Duplicate ▸*, *Duplicate as double ▸* (input
paths only) and *Apply layout ▸*.  With two or more paths, the Paths
header ends with *Hide disabled* / *Show all* at the group edge, with a
*Match paths* button to its left that opens the Match paths sheet
(§6.7).  One path hides it: matching a
path to itself means nothing.

Every strip ends in the same row: meter and fader, value, then *M* (and *S*
on paths, then the pan), so the faders line up across the screen.

**Input strip**

- *Device* / *File*, two interlocked lit buttons (§4.5): exactly one
  lamp is lit.  The input device stays
  open as the clock either way; only what the paths hear changes, never a
  mix of both.
- Device name, driver and channel count.  A click opens Setup › Input.
- *In 1* / *In 2*, lit buttons (§4.5).
- Scope: the input before any path, so a gate never shows here.  A quiet
  input is zoomed up to ×32 (+30 dB): down at once on a louder peak, back
  up after 1 s at 6 dB/s.  The top-right corner shows the zoom, rounded to
  a power of two, from ×2, or *Demo* on the demo device.  A click opens the
  scope sheet at true scale: input and output overlaid, the peaks, and the
  sample count.  On the demo device the sheet's state reads *Demo*, the
  peaks and the count show em dashes, and a note names the demo device.
- *Driver panel* when the input is ASIO.  Disabled until the bridge runs on
  that driver, with that reason on hover.
- Input gain fader, stereo meter.

On *File* the header reads *File* in the accent, and the strip
holds:

- the file name with a `▾`: *Open file…* (a native dialog, parented like
  the folder dialogs), the recent dry takes, *Show in folder*; under it
  `WAV · 2 ch · 48 kHz` in the secondary text colour.  A file at another
  rate than the run rate reads `WAV · 2 ch · 44.1 kHz · resampled`, with
  `Resampled to 48 kHz` on hover;
- play / pause, *Loop*, a position bar that seeks on click or drag, and
  `elapsed / length`;
- *In 1* / *In 2* pick the file's channels the way they pick the device's.
  A mono file lights only *In 1*;
- the input gain fader trims the file; the meter reads the file.

At the end of the file without *Loop* it stops and the paths hear
silence; nothing switches back to *Device*.  A file at any rate plays:
the reader resamples it to the run rate, and the position, `elapsed /
length` and seeks stay in the file's own time.  The last file is a
preference; a session does not store *File* (§3.1).  A reader thread
fills a lock-free ring; the callback only pops.

**Path strip** (one per path, in path order)

- A 3 pt cap in the path colour, then the name with a `▾` and its menu:
  a name field (Enter, or leaving the field, renames; names are unique),
  *Open path sheet*, *Stages ▸* (a checkbox per built-in: *Double*,
  *Pitch*, *Compressor*, *Gate*, *Cab*, *Pre EQ*, *Post EQ*), *Colour ▸*,
  *Duplicate (muted)*, *Duplicate as double* (disabled on a return or when
  no path can be added, the reason on hover), *Apply layout ▸*, *Remove*
  (two-click confirm: it drops the path's effects).  An issue marker
  follows the name when an issue points at this path.
- Hovering the strip draws a 1 pt edge in the path colour; while a sheet
  on the path is open the edge is 1.5 pt and the strip carries a light
  tint of that colour.
- *Source* button: `In 1 · mono`.  It opens the source popover: a 2 × 2
  grid (In 1, In 2 → L, R) and *Stereo* / *Mono*.  When the path outputs
  are not both on, the button adds `· L only` or `· R only`.
- The chain (§4.2), in signal order: *Double* and *Pitch* (neither on a
  return), *Comp* when it sits before the EQ, *Pre EQ*,
  *Gate* when it sits before the effects, *Amp* when it sits before the
  effects, the effects group, *Comp* when it sits after the effects, *Amp*
  when after, *Cab*, *Comp* when it sits after the cab, *Gate* when after,
  *Post EQ*.
- The chain's latency and the path's DSP load.  The DSP alarm is raised on
  the total (`app::issues`); the strip of the path with the
  largest share carries its marker.
- Level fader, M, S, then the pan and its value (`C`, `L40`;
  double-click centres it).  A muted path dims its fader, its legend and
  its meter to 45 %, and lights M.  While any path is soloed, the others
  dim the same way.  Under the fader readout, *match +2.5*
  in the accent colour while the path's loudness match is not zero; a
  click opens the path sheet.  Nothing is drawn at 0 dB.

**Master strip**: *Master*, level fader, M.

**Output strip** (clock output first, then extra outputs in their order)

- Name, and a badge: *Clock*, *Extra*, *In graph* (a PipeWire extra
  output), *Virtual*, or in amber *Missing · retrying*, *Starting*,
  *Error*.
- *Plays*: one dot per path, filled when any of its channels play here.
  On an empty map a click applies *Out 1/2*.  On a plain *Out 1/2* map it
  clears it.  On any other map it opens the output sheet, so a custom map
  is never lost to one click.
- *Metronome*, a lit button (§4.5): the word on a wide strip, a
  metronome glyph on a narrow one.  It changes only the output's click channels: on
  restores the channels last used (a `last_click_mask`,
  `#[serde(default)]`), or channels 3 and 4 on a device with four or more,
  or 1 and 2.  Native PipeWire extra outputs take at most two click
  channels (`app/output_devices.rs`).
- Buffer: on the clock output, the output mode and its real buffer time; on
  an extra output, the bridge buffer (`auto 5.3 ms`), or *In graph*.
- Limiter reduction bar.
- Short-term loudness in LUFS.  The output trim has its own line under the
  fader readout, *trim +3.0*, while it is not zero; a click opens the
  output sheet.  Learn is one-shot; nothing moves on its own.
- One meter bar per device channel (2–8; thinner when there are more), the
  level fader, M.
- Clicking the strip anywhere else opens its output sheet (§6.2).

#### Board view

The chain drawn as pedals on a floor: one row per path, the input card on the
left, the master and the outputs on the right, and the cables in the two
gutters.  The input card fits its controls instead of filling the board
height.  It is another view of the same setup: every pedal but *+ Add
effect* is a stage of §4.2, and a pedal opens the same sheet.  The body
scrolls vertically when the rows do not fit.

The column header (30 pt) reads *Input*, *Paths · n of 4* and
*Master · Outputs*.  The *Paths* header carries *Expand all*, *Collapse
all* and *Hide disabled* / *Show all*.  Collapsing is window state, so it
is not saved.

**Path row**

- A card with 4 pt corners, a 3 pt cap in the path colour along its top
  edge, and a 40 pt header.  Rows are 16 pt apart.
- Hovering the card draws a 1 pt edge in the path colour; while a sheet on
  the path is open the edge is 1.5 pt and the card carries a light tint of
  that colour.
- The content under the header is the floor: `well`, a `line` hairline
  under the header, and a rail every 23 pt (`text3` at 7 %).  On a row whose
  middle drops into a well, the lower tier is `floor_low`, starts 8 pt above
  the well with a `line` top edge and an 8 pt inset shadow.  The well's band
  is `slot` at 18 %, with a `line2` hairline at the pedals' top and another
  2 pt below their bottom.
- Header, left to right: the collapse chevron, the name and its menu (the
  mixer strip's actions), *Source*, *Bypass all*, the chain latency
  (`1.3 ms`, hover *The chain's latency*), the DSP load, a meter, the level
  fader and its value, *M*, *S*, then the pan and its value (`C`, `L40`;
  double-click centres it).  *Bypass all* shows while the row is open
  and the path has an effect.  The name never drops; it shortens with an
  ellipsis.  A narrow column hides the meter and the level value, then the
  DSP load, *Bypass all* and *Source*; the name's full text is reserved
  before any of them shows.  The pan knob stays, and the level fader
  shortens to 64 pt before the name floor gives way.  A click anywhere in
  the header but its controls opens the path sheet, as on a mixer strip;
  the readouts, the meter and the DSP load count as header.
- In signal order: *Double*, *Pitch* (neither on a return), *Comp* when it
  sits before the EQ, *Pre EQ* and a *Gate* before the effects on the upper
  tier; the NAM stages, the effects, *Comp* when it sits after the effects
  and *+ Add effect* in the middle; *Cab*, *Comp* when it sits after the
  cab, a *Gate* after the effects and *Post EQ* on the upper tier when it
  fits.
- One tier when all of it fits the path column, with a longer wire before
  the back pedals.  Otherwise the front and the back stay on the upper tier
  and the whole middle moves into a lower well that scrolls sideways as one,
  with a 3 pt thumb.  When the column is too narrow for both ends together,
  the back joins the middle in the well and the path's outlet leaves at that
  tier's jack height.  No upper pedal paints outside the row; when even the
  widest upper band would not fit narrow pedals, the board scales its pedal
  metrics down together.  The elbows into and out of the well turn with a
  14 pt radius after a 10 pt stub from the jack, so the drop clears the pedal
  beside it; a cable inside the well stops at its edge.  The well's in and
  out sockets sit 4 pt inside their edges, each with a lead to the nearest
  pedal.
- A collapsed row is the header alone, in the `slot` fill, with the chevron
  pointing right.
- The group names *Amp* and *Effects* sit above their runs, in the padding
  over the cable, in `text2`, on a one-tier row only.

**Pedals**

- 96 × 148 pt with 18 pt wires and a 14 pt outer lead while the row fits
  without horizontal scrolling; when that row would scroll, it uses
  70 × 148 pt pedals with 12 pt wires and an 8 pt lead first.  Each row
  chooses its own set.  Below 414 pt the set scales down to keep the widest
  upper band inside the row.  Stage-coloured enamel with a dark edge, soft
  drop shadow and 8 pt corners.  Off stages have a dashed border that
  follows their rounded corners, inset 2 pt.
  Off, bypassed, paused and failed stages keep their face with a faint
  enamel tint over `bg`.  Their displays, grilles and footswitches dim.
  A jack sits at the vertical centre of each side, where the cables meet
  the pedal.
- A 4 pt tab in the path colour, inset 8 pt, with its bottom corners
  rounded, sits at the top edge: full while the stage is on, dimmed otherwise.
- The top line: the LED on the left, a word on the right — *On*, *Bypass*,
  *Off*, *Paused* or *!* — shortened with an ellipsis if the pedal is
  narrow.  The LED uses the dark palette over a dark socket: copper when
  on, yellow ring when bypassed or paused, neutral ring when off and red
  ring when failed.  Hovering a failed pedal gives the reason.
- Both themes use the enamel colours in `theme::pedal_material`.  Model,
  effect and cab capture names wrap to two lines, then ellipsize.
  - EQ uses a silver enclosure and a recessed blue display with its name
    and response curve, sampled at the path's rate, 20 Hz–20 kHz and ±12 dB.
  - NAM is cream with a recessed display for the model name and mono load
    readout.
  - *Cab* has a brown enclosure and recessed grille with a speaker
    silhouette and capture name.
  - *Pitch* is red, *Comp* is blue, and *Double* and *Gate* are off-white.
    Each has a name and a recessed readout.
  - Effects print their name and latency on the enamel.  Reported plugin
    categories give phaser orange, delay off-white, compressor blue and
    pitch red.  Other effects are silver.
- The footswitch sits in a 38 pt dark mounting ring at the bottom centre.
  Its flat brushed metal cap lightens on hover and sinks 2.5 pt on press.
  Keyboard focus adds a copper ring.  The switch toggles the stage or its
  bypass, and the lamp above shows the state.
- Selected: the path-colour outline over a dark edge.  The body and LED
  use a dark inset ring for keyboard focus.
- *+ Add effect* is the dashed pedal at the end of the middle.  Its label
  shortens with an ellipsis when the pedal is narrow.  A click opens the
  browser at the end of the chain; at 32 effects it is disabled with *32
  effects is the most*.

**Cables**

- Left gutter: one cable from every input channel that feeds the path, to
  the path's inlet.  A return has none.
- Right gutter: one cable from each path's outlet to the master's inlet; all
  of them end on that point.
- The master's bottom left sends a bus down the 10 pt margin inside the
  output column, to the last output's inlet height, with a stub into each
  output's inlet.  It is `text2`, not a path colour.
- A path that sends to a return, with the send above off, gets a second cable
  from its outlet to the return's inlet.  It leaves into a lane in the output
  gutter, crosses the 16 pt gap beside the return, and comes back in to the
  inlet from the input gutter.
- Lanes are vertical tracks in a gutter, one per path, counted outward from
  the path cards, so a row's own vertical run does not cross a neighbour's
  horizontal run when the rows are in order.  A crossing that remains gets a
  5 pt semicircle hop centred on it, bulging away from the cards, on the
  cable in the outer lane.  A vertical run under 16 pt cannot hop, so that
  cable takes the next lane.
- A live cable is the path colour at `0.85 + 0.15 ×` the path's meter, 3 pt
  wide with round ends, over a 6 pt `bar` stroke.  A muted path, and one
  dimmed because another is soloed, draws dashed: 2 on, 6 off, at 0.5.
- The input channel's fan and the master's per-path inlets each leave one
  rounded `line2` terminal on the card edge, wide enough for the fanned
  cables.  The path inlet and outlet and the well's in and out carry a jack:
  a ringed socket in the path colour, `slot` fill, 4.5 pt radius.  The
  output inlets use the same socket with a `line2` ring.

**Cards**

Rows inside a card sit 8 pt apart.

- *Input*: the device name (a click opens Setup ›
  Input), driver and channel count, *In 1* / *In 2* (one width, room for
  a two-digit channel), each centred on its
  jack's row with a 1 pt trace to the jack (`text3` while that channel is
  on, `line2` while off), then *Device* / *File* splitting the card's
  width equally,
  the scope (a click opens the scope sheet), *Driver panel* for ASIO, and
  input gain over a stereo meter.  On *File* it is the input strip's *File*
  mode: the accent *File* header, the file name and its menu, transport,
  *Loop*, position
  bar, the resampled note and the stop at the end.
- *Master*: the name and the path count over a meter, the level fader, its
  value and *M*.
- *Master* spans the whole output column; the output cards start 30 pt in
  under it, leaving the bus margin.
- One card per output, 120 pt, in four rows:
  - the name, then the clock output's clock icon (hover: what the clock
    output is), or the badge's word for any state but *Extra*;
  - the *Plays* dots, then on the right the trim line while it is not
    zero, the metronome as a lit button, and *M*;
  - the meter;
  - the level fader and its value, across the card.

  The card has no limiter bar; the output sheet and the mixer strip show
  the limiter's reduction.

  The buffer line and the loudness are on the name's hover.

  A click elsewhere opens the output sheet.
- *Add path* under the rows opens *Empty path*, *Effects return*,
  *Duplicate ▸*, *Duplicate as double ▸* and *Apply layout ▸*; *Add
  output* under the outputs opens the device list and shares each output
  card's left and right.  Both carry the mixer's disabled reasons.

**Editing from the board**

- A click on a pedal opens its sheet; a double-click on an effect opens its
  editor, or its controls (Setup › Effects).
- Drag an effect among the path's effects, or a NAM stage among the path's
  NAM stages, to reorder it; the built-in stages do not move.  A 2 pt accent
  line shows where the drag would land.  A move closes the effect's open
  editor.  Alt+↑ / Alt+↓ moves the focused effect or NAM stage.
- The context menu is the chain row's: an effect's is *Editor*, *Controls*,
  *Bypass*, *Move up*, *Move down*, *Remove*; a NAM stage's is *Bypass*,
  *Move up*, *Move down*, *Remove*; *Comp*, *Pre EQ*, *Gate*, *Cab* and
  *Post EQ* offer *Bypass* and *Remove*; *Double* and *Pitch* read *Turn on* /
  *Turn off* and *Remove*.  An effect's or NAM stage's *Remove* stays open
  as *Remove: click again* for the second click.
- The LED switches the stage: it bypasses an effect and switches the other
  stages on or off.
- The chevron collapses one row; *Expand all* and *Collapse all* do every
  row.
- The sheets are unchanged, with one addition: a sheet on a path — a
  stage's or the path's — carries the path colour at 2 pt along its top
  edge; the output, scope, match paths and diagnostics sheets keep the 1 pt
  `line` edge (§4.3).

### 3.4 Tuner

A full screen (board 4), opened with *Tuner* or Ctrl+T and left with Esc,
*Tuner* or Ctrl+T.  The title bar and the status bar stay.  Analysis and auto-mute follow the
tuner screen (`app/tuner.rs`, `app/bridge.rs`).

- It always listens to the input device, also while the paths hear the
  file input.  Auto-mute mutes the file playback with the rest.
- While auto-mute holds the outputs, a strip under the title bar says
  *Outputs and the metronome are muted while you tune*.
- The note, very large, its octave, the target and the heard frequency.
- The ±50 cent needle with the in-tune band and its centre, or the strobe:
  three discs seen from the front, sliding sideways (flat to the left,
  sharp to the right).  In All strings either gauge is one face per
  string across the row, taken from the window this frame.  A strobe face
  is scaled by its width over the row, so the discs keep the full strobe's
  bar count.  A needle's arc is fitted to the column.  Each face heads
  with its string and its cents.
- Cents and the state: *tune up*, *tune down*, *in tune*, *centered*
  (within the centre band).
- With a tuning: one cell per string with its note, target Hz, cents, a
  mark and the state, and *4 / 6 in tune*.  The string the face is
  following is underlined in its pitch colour.  A pinned string has an
  accent border.  The harmonic marker is a small
  *H* on the cell.  Chromatic shows *Pick a tuning to see each string*.
- Level and confidence: a thin bar under the scale.  The readout is a
  fixed column, right aligned, wide enough for a signed `xxx.x` level.
- Bottom bar: *Tuning* (Chromatic and the 20 tunings, grouped Guitar,
  Extended, Bass), *A4* (−/+), *In tune within* (±3, ±5, ±10), *Input*
  (L, R, Sum), *Listen* (Single note, All strings), *Mute while tuning*
  (switch), *Needle* / *Strobe*.
- The bar is pinned to the bottom.  At the 1280 × 720 minimum and 100 %
  *Size* it fits on one row.  In a window narrower than about 1228 pt (the
  minimum at a larger *Size*) it splits into two rows, *Tuning*, *A4*,
  *In tune within* and *Input* above *Listen*, *Mute while tuning* and
  *Needle* / *Strobe*.  The note, gauge, level and string cells scroll
  above it, so every control stays reachable.
- When the bridge is stopped: *Start the bridge to tune* with *Start*.

### 3.5 Setup

One scrolling screen, two columns (board 5).  *Done* returns to the
console.

Left: devices.

- **Input**: one device list grouped *Direct* (ASIO, PipeWire, ALSA hw:)
  and *System* (WASAPI, DirectSound, MME, PulseAudio).  Always-visible
  *Search* above the list (substring, or `*` wildcards on label and
  backend).  Denser single-line rows (~30 px) show driver, channels,
  *In use*, *Demo device*.  After 5 rows the list scrolls in a fixed
  viewport (so the page scroll cannot crush it); the *In use* row stays
  pinned above the scroll.  Picking an ASIO row sets
  `use_asio_input` and `asio_idx`; any other sets `input_idx`.  Then
  *Rate* and *Buffer size*, the
  driver line (what the driver really runs, why it differs, hover for
  detail), and *Driver panel* for ASIO.
- **Clock output**: the same list (Search, denser rows, nested scroll,
  pinned *In use*), *Rate* (*Match input* or a rate), *Buffer size*,
  *Output mode* (§2.1; disabled with the reason for ASIO, DirectSound
  and MME), the driver line, and *Check driver* while it has not been
  checked.  On Windows the ASIO4ALL conflict warning shows here.  When the
  input and the clock output use the same ASIO driver, the output has no
  rate or buffer of its own: it shows the input's and says *Input and clock
  output share this ASIO rate and buffer.*
- *Rescan devices*, the PipeWire graph line (its buffer size, and whether
  the ALSA buffer size fits it), and the platform's driver note.

Right: time and preferences.

- **Latency**: the estimate as a large number and a stacked bar of its
  parts: *In*, *Bridge buffer*, *Chain*, *Out*, *After RigWerk* (the graph
  delay after RigWerk's node), *Alignment*.  The estimate is for the clock
  output: the slowest audible path routed there, including that output's
  alignment (`RigWerkApp::heard_estimate`, replacing the selected-path
  estimate in `app/budget.rs`).  Under it, the measured latency with its
  rates, buffers, mode and age, *stale* with the reason, and *Measure
  latency…* (§6.6).
- **Clock**: drift, *Drift correction* on/off, the bridge buffer (*Auto* /
  *Minimum* / *Fixed*, the size when fixed, the live fill), and dropouts.
  With one shared clock: *One clock: no bridge buffer needed*.
- **Start**: *Start the bridge when RigWerk opens*.
- **Appearance**: *Theme* (System, Dark, Light), *Language* (English,
  Deutsch, Español; each named in itself, applied at once) and *Size*
  (80–120 %, default 100 %).
- **Effects**: *Double-click an effect opens* (*Editor* / *Controls*), the
  plugin folders that are scanned, *Rescan plugins*.
- **Recordings**: the folder, as a text field.
- **Help**: the setup guide for this platform, as collapsible sections,
  and *About*.

## 4. Components

### 4.1 Fader and meter

- Meter bars of 5 pt (2–3 pt when a strip shows more than two channels), a
  scale (0, 6, 12, 24, 48), a fader cap of 24 × 12 pt on a 3 pt rail, and a
  unity tick wider than the cap.
- The board's horizontal level caps are 9 × 14 pt.  Both fader orientations
  use a matte grip with a cream index mark across the direction of travel.
  The grip lightens on hover and darkens while held.
- A shallow cutout surrounds each meter bank.  The cutout is darker than
  the panel and lighter than the bars inside it, shaded along its upper
  edge and its left and right sides.  Meter scales and level readouts sit on the
  panel beside it.  A horizontal meter's track carries 1 pt `line2` marks
  at −24, −12 and −6 dBFS under its fill.  The board's horizontal level
  faders have no cutout: the track starts at the meter's left edge, and
  at the bottom of the range the cap overhangs it into the card's padding.
- In a mixer strip the vertical fader sits in a slot through the panel,
  darker than any well, with a light lower lip; the cap and the unity tick
  ride over the panel.  The meter's cutout sits
  just clear of the tick, and its bars run the length of the rail.
- A strip that shows the meter's scale also prints the fader's legend on
  the panel right of the slot: the top of the range (`+6`), `0`, the
  bottom (`36`), and 10, 20 and 40 where they leave 15 pt to the next
  mark.  Below unity it is unsigned, as on a console.  A strip too narrow
  for it drops it with the meter's scale.
- One taper on every fader: unity at 75 % of the travel whatever the range,
  linear above it, bent below it so the travel near unity is finer than
  near the floor.
- Meter colours: `meter` up to −6 dBFS, `meter_hot` to −1, `error` above.
  Peak hold 1.5 s as a 2 pt line, drawn only above the floor.  A clip latches red until clicked.
- The pan on the strips and the board header is a 24 pt knob: a matte
  cap with a cream pointer, a 270° track with a mark at the top, and an
  `accent` arc from the top to the pointer.  Drag right or up turns it
  right, 0.01 per pt (Shift 0.002); scroll and the arrow keys step 0.05
  (Shift 0.01); double-click centres it.  The path sheet keeps a slider.
- Drag 0.1 dB per pt near unity, Shift for fine, double-click for `0.0 dB`,
  scroll ±0.5 dB.  Double-click the value to type one.
- Fader height: `clamp(strip_height × 0.3, 140, 300)` pt.

### 4.2 Chain rows

- 28 pt high, 3 pt corners, `slot` fill.  An LED dot (filled: on; ring:
- 28 pt high, 3 pt corners, `slot` fill.  An LED dot (filled: on; ring:
  bypassed on an effect, or off for *Double* and *Pitch*), the name, then a
  mini curve (EQ), the threshold (Gate), the ratio (*Comp*: `4:1`), the
  delay (*Double*: `20 ms`, *Off*), the shift (*Pitch*: `−2 st`, `−1.95 st`
  with cents, *Off*) or the latency (effect).
- Selected: the path's colour outline and a tint of that colour.  Failed to
  load: the name in
  `error_text` with an icon, *Didn't load* and the reason on hover.  Paused
  while restarting: a pause glyph.
- Click selects and opens its sheet.  Click the LED to bypass an effect; on
  the *Double* and *Pitch* rows it switches the stage on or off.
  Double-click an effect opens its editor or its controls (Setup).
  Right-click: *Editor*, *Controls*, *Bypass*, *Move up*, *Move down*,
  *Remove* on an effect; *Bypass*, *Move up*, *Move down*, *Remove* on a
  NAM stage; *Bypass* and *Remove* on *Comp*, *Pre EQ*, *Gate*, *Cab* and
  *Post EQ*; *Turn on* or *Turn off*, then *Remove*, on *Double* and *Pitch*.
- Drag a row to reorder inside its chain; the list scrolls at its edges.
  Alt+↑/↓ moves the focused row.  Moving an effect closes its open editor,
  as moving an effect does; the hover on the drag handle says so.
- The effects header: *Effects n*, the group's latency, and *Bypass all*
  (lit with the accent while on).  On a narrow strip the latency drops
  first, then the heading shortens with an ellipsis while screen readers
  keep the full heading and latency.
- *+ Add effect* (dashed) is the last row.  It opens the browser for that
  position.  At 32 effects it is disabled with *32 effects is the most*.
- With *Hide disabled* on, the chain lists only stages that pass signal.
  A bypassed effect, a stage switched off, and a disabled NAM block leave
  the list; the empty NAM add row and *+ Add effect* stay.
- A stage removed from the path's *Stages* list has no row at all, with
  *Hide disabled* on or off.  Removing is not bypassing: it turns the
  stage off and keeps its settings, so showing it again brings it back off.

### 4.3 Sheet

A bottom sheet over the console, for one thing at a time (boards 2, 7).
It appears at once; nothing tweens.

- Height 40 % of the console, at least 300 pt, resizable by its top edge.
  The height is a preference (`sheet_height`, `#[serde(default)]`, clamped
  in `sanitize_preferences`).  The edge itself is a 1 pt `line` stroke, or
  the path colour at 2 pt while the sheet is on a path or one of its
  stages.
- Header: the path dot and name, `/`, the item's name, its switches, *‹
  previous* and *next ›* through the chain, *×*.
- It covers the lower part of the strips, faders included.  While it is
  open each strip shows a 4 pt horizontal meter under its name, and the
  sheet holds the level of what it edits (path sheet: path level; output
  sheet: output level).  It sits between the title bar and the status bar;
  both stay visible and keep working.  A body taller than the sheet
  scrolls, with a bottom fade and `n more · scroll`.
- Esc closes it.  Selecting another stage swaps its content.

### 4.4 Drawer

A right-side drawer, 460 pt, with a 38 % scrim over the rest (board 3):
the effect browser and the issues.  It appears at once.  It sits between
the title bar and the status bar, and the scrim covers only the console
body, so both bars stay visible.  Esc or a click on the scrim closes it.

### 4.5 Controls

- Outline buttons and text fields 28 pt high, 4 pt corners; the title
  bar's controls, chips and segmented choices 32 pt.  Kinds: *outline*
  (default), *ghost* (title bar), *primary* (one per screen: *Done*,
  *Measure*), *danger* (only the second click of a confirm).
- Hover lights the border and leaves the fill. An outline control's
  border becomes `accent`. A toggle that is on keeps its fill and
  brightens the border and the letter to `accent_text`. A segmented
  choice does the same for the segment under the pointer: an unchosen
  one lights its border, the chosen one brightens that border, and a
  press fills `accent_bg`. A list row (a chain row, a browser row)
  lifts its fill to `line`; selection keeps the accent fill and stroke.
  A control
  with no border, such as a name or a menu row, fills `slot` on hover.
  A dashed add target turns its dashes `accent`. A path-coloured
  control (a Plays dot, a colour swatch) hovers in that path colour.
- *M* and *S* on the strips and the board, the input's *In 1*,
  *In 2*, *Device* and *File*, and each output's *Metronome*, are lit
  push-buttons, not outline toggles
  or a segmented choice: a matte cap (the fader grip) with a cream letter and a
  lamp above it, raised on a 1.5 pt shadow.  The lamp glows `accent` while
  on and stays dark while off.  The cap lightens on hover and sinks while
  pressed.
- Keyboard focus is its own mark: a 1.5 pt `accent` ring inside the
  control's edge, on every painted control, the faders included.  It is
  not selection; a selected row keeps its accent fill and stroke, and a
  focused unselected row only gains the ring.  egui's own buttons and text
  fields have no face for focus apart from `active`, so they show the
  hover face while focused.
- A double-click on a slider's track restores its default: the stage's
  or the effect's own, `0 dB` for a send, and zero on any other range
  across zero.  On an editable
  slider a double-click on the number still types one.
- Segmented controls for exclusive choices; toggle chips for
  independent switches.
- Dropdowns show the value and a chevron; from 8 items they have a filter.
- Hover text on every control whose label does not say everything.  This
  is where the explanations go, shortened.
- Every control has an AccessKit label matching its visible text, or
  saying what an icon does (*Mute master*).  The label carries the action;
  the hover text explains, and is a bonus for the mouse.  The UI tests find
  controls by these labels, and screen readers read them: eframe's
  `accesskit` feature is on (AT-SPI on Linux, UI Automation on Windows).

## 5. Scaling

All sizes are in egui points.  With *Size* at 100 % and no OS scaling, a
point is a pixel.  At 125 % OS scaling a 1920 × 1080 screen is 1536 × 864
points; at 150 % it is 1280 × 720.

### 5.1 Limits it must hold

| Thing | Most | Source |
|---|---|---|
| Paths | 4 | `audio::path::MAX_PATHS` |
| Effects per path | 32 | `plugins::MAX_EFFECTS` |
| Outputs | clock + 4 extra (one may be virtual) | `output_map::MAX_EXTRA_OUTPUTS` |
| Channels per output | 8 | `output_map::MAX_OUTPUT_CHANNELS` (and the `u8` click mask) |
| Input channels | 2 | `input_channels: [bool; 2]` |
| Installed plugins | unbounded (1000+) | scan |
| Sessions, issues | unbounded | preferences, `app::issues` |

### 5.2 Console width: density steps

The console takes the widest step that fits the window, in this order:

| Step | Input | Path | Master | Output | What changes |
|---|---|---|---|---|---|
| 1 Normal | 188 | 224 | 112 | 160 | everything shown |
| 2 Compact outputs | 188 | 224 | 112 | 96 | outputs lose the subtitle; *Plays* becomes dots |
| 3 Narrow paths | 132 | 172 | 88 | 96 | chain rows lose the mini curve; names get an ellipsis |
| 4 Mini outputs | 132 | 172 | 88 | 64 | outputs lose the dB scale, buffer and limiter bar, and the badge becomes an icon; meter, fader, value, *Plays* dots and M stay |
| 5 Scroll | 132 | 172 | 88 | 64 | the paths group scrolls sideways; Input stays left, Master and Outputs stay right |

Everything a step hides stays on hover and in the output sheet.  In step 5
the *Paths* label shows a dot per path; a click scrolls that path into
view, and selecting a stage in a hidden path scrolls too.

Width needed = 24 (window padding) + 36 (group gaps) + 80 (two add columns
and their gaps) + input + paths + master + outputs, where n strips of
width w take n × w + (n − 1).  At step 5 the visible path count is
(visible width + 1) / (path width + 1), rounded down to one decimal.

| Setup | Step 1 | Step 2 | Step 3 | Step 4 | At 1440 | At 1280 | At 1040 |
|---|---|---|---|---|---|---|---|
| 1 path, clock output | 824 | 760 | 628 | 596 | 1 | 1 | 1 |
| 2 paths, 3 outputs (README set) | 1371 | 1179 | 995 | 899 | 1 | 2 | 3 |
| 4 paths, 4 outputs (board 6) | 1982 | 1726 | 1438 | 1310 | 3 | 5 (3.8 paths) | 5 (2.4 paths) |
| 4 paths, 5 outputs | 2143 | 1823 | 1535 | 1375 | 4 | 5 (3.4 paths) | 5 (2.0 paths) |

`ui/pages/console/density.rs` is a pure function from the available width
and the strip counts to the step and the scroll width.  Its tests are this
table.

### 5.3 Chain height: 32 effects

- The chain column is at most the height the strip gives it.  The latency
  line keeps the 24 pt under that column, and a chain row does not paint
  over the fader.  The latency line and every chain row stay reachable.
  A hidden stage has no row; the rows below it move up.
- *Double* and *Pitch* (on or off, like *Pre EQ*; absent on a return),
  *Comp* when it sits before the EQ, *Pre EQ*, *Gate* when it sits before
  the effects, and the NAM rows before the effects stay above the effects.
  *Comp* when it sits after the effects is the last row of the effects
  group and scrolls with it.  The tail under the group is *+ Add effect*,
  the NAM rows after the effects, *Cab*, *Comp* when it sits after the
  cab, *Gate* when it sits there, and *Post EQ*.
- When those rows and at least one effect row fit, the effects group gets
  the height left over and scrolls, and the tail stays pinned under it.
  The group has no 64 pt minimum, so a short group is actually short.  It
  is not held open for a row when that row is taller than the space left.
  At 1440 × 900 a chain with two NAM blocks still fits one effect row, so
  the tail stays pinned and the latency line keeps its slot.
- When they do not fit (at the 1280 × 720 minimum), the effect rows are laid
  out in the column and the whole column scrolls inside that height.  The
  latency line stays outside the scroll.  One scroll at a time: the
  effects group is not a scroll inside the column.
- While the effects group scrolls: a 3 pt thumb, a fade at the bottom
  edge, *n more · scroll*.  While the column scrolls, the same thumb and
  the same fade.  The wheel scrolls whichever one is open, not the console.
- The selected effect, and one being dragged, stays in view.
- Each path scrolls on its own, so the faders stay on one line.

### 5.4 Other lists

- **Effect browser**: a virtual list (`ScrollArea::show_rows`, rows of a
  fixed 52 pt), so 1000 plugins cost the same as 10.  Search matches name,
  maker, format and category, ranked by prefix match, then favourites, then
  recent use.
- **Output sheet channel grid**: one column per output channel (at most 8),
  one row per path channel (at most 8) and one for the metronome.
- **Session menu**: scrolls after 12 sessions, with a filter from 8.
- **Issues drawer**: scrolls.

### 5.5 Screens at the minimum window

At 1280 × 720 and 100 % *Size* the window has 638 pt between the 52 pt
title bar and the 30 pt status bar, less while a banner shows or at a
larger *Size*.  Each screen takes that height as follows.

| Screen | What holds | What scrolls or drops |
|---|---|---|
| Console | Title bar, strips, the live readings | Paths follow the density steps (§5.2); each chain scrolls inside its strip (§5.3) |
| Setup | Two columns; *Latency* at the top right; *Done* | The page scrolls; each device list scrolls after five rows plus its pinned *In use* row |
| Tuner | Title and status bars; the pinned bar in one row (two above 100 % *Size*) | The note, gauge, level and string cells scroll above the bar |
| Board | Column header; the master and outputs; every path name, ellipsized | The body scrolls; a path header drops the meter and value, then DSP, *Bypass all* and *Source*; the well scrolls sideways |
| Sheets | Header; the status bar below | The body scrolls inside the 300 pt minimum with a bottom fade and an approximate `n more · scroll` count |
| NAM and cab sheets | Header; the two columns side by side | Their lists scroll; at the 300 pt sheet about four 28 pt rows show at once |
| Drawers | Both bars | The 460 pt drawer sits between them; the list scrolls |
| Measure latency | The whole window | Nothing; a fixed 520 pt panel, auto-height, always inside the window |

## 6. Sheets and drawers

### 6.1 Stage and path sheets

**EQ** (Pre EQ and Post EQ, board 2): the curve with its five band handles
(low shelf, three bells, high shelf) and the band table (type, frequency,
gain, Q, on).  Header: *On* / *Bypass*, *Flat*.  Drag a handle for
frequency and gain, scroll for Q, double-click to reset a band.  Gain ±12
dB in 0.1 dB steps, Q 0.3–6.  The hover texts say what the pre and post EQ
are for and what shelf and bell Q mean.

**Gate**: threshold, range, hysteresis, attack, release and hold, each with
its value and a hover text; a reduction meter;
a *Position* picker (before the effects / after the cab, named as below),
with the chosen slot's hint under it; *Listens to*: *Gated signal* / *Dry
input*; *Reset* (keeps on/off).

**Compressor**: threshold, ratio, attack, release, knee and makeup, each
with its value and hover text; a *Reduction* bar on a 24 dB full scale;
a *Position* picker (before the pre EQ / after the effects / after the
cab), which also moves its chain row, with the chosen slot's hint under it;
*Reset* (keeps on/off).  The summary says it is causal, adds no latency, and
the first transient can pass.  At one gap the compressor precedes the gate.

**Position labels** (gate and compressor): a position is named by the row
the path shows beside it on the effects' side, *Before …* ahead of the
effects and *After …* past them: *Before the pre EQ*, *Before NAM* (or
*Before effects* with no NAM row there), *After effects*, *After the cab*
(or *After NAM*).  The gate and the compressor are never that row, so a
placement reads the same in both sheets.  When two positions would name
the same row (nothing shows between them), the one further from the
effects names its other side: without the pre EQ the compressor's first
position reads *After Pitch* (or *At the input*); without the cab and a
NAM row after the effects, the last reads *Before the post EQ* (or *At
the output*).  A hidden stage is never named.  The hints say what a
position is for and name no neighbour.  A move's log line repeats the
label: *Compressor now sits after the cab.*

**Double**: header *On* / *Off* (no bypass); *Delay* (5–60 ms in 1 ms
steps, default 20 ms, shown as `20 ms`) and *Drift* (0–25 ms, default
2 ms: how far an attack may land early or late; the copy stays at least
5 ms behind the dry path, and that is the stored value);
the summary says it is first in the chain and the other paths do not wait
for it; under the controls, what it is for and *Duplicate as double*;
*Reset* (delay and drift; keeps *On* / *Off*).  A *Delay* change crossfades.
Not on a return: a path that becomes one closes the sheet.

**Pitch**: header *On* / *Off* (off takes the stage and its latency out of
the chain); *Semitones* (−12 to +12, a track with − and
+), *Cents* (−50 to +50), *Wet* (default 100 %), *Delay* (4–40 ms in
1 ms steps, default 4 ms, shown as `4 ms`; its hover: shorter for single
notes and power chords, longer for full chords); the summary says it is
after *Double*, that it sums a stereo source to mono and the path waits
the latency at the shown rate, and what the shifter is for (attacks
intact, best for single notes and power chords; full chords chorus, less
with a longer delay); *Engine* *Tight* / *Spectral* (default *Tight*);
for *Spectral*, *Mode* *Ultrafast* / *Balanced* / *Sustain* (default
*Balanced*; hovering one shows its held-notes, palm-mutes and feel ratings;
the chosen mode's use under the controls) in place of *Delay*, the latency
beside *Engine*;
*Reset* (shift, wet, delay, engine and mode; keeps *On* / *Off*).  An
engine or mode change dips like switching on.  Not
on a return: a path that becomes one closes the sheet.

**NAM**: header *On* / *Bypass*.  The intro says a `.nam` file is a frozen
capture, so there are no amp knobs.  Folder field with *Paste* / *Browse*
(a folder dropped on the sheet is taken); the list shows each capture with
its kind (`A1 Standard`, `A1 Lite`, `A1 Feather`, `A1 Nano`, `A1`, `A2`,
`LSTM`, `Linear`, `Sequential`).  *Before effects* / *After effects*;
*Input* and *Output* (−24 to +24 dB in 0.1 dB steps, shown as `0.0 dB`);
*Width* for a slimmable capture (0.00–1.00, default 1.00); *Auto level*
with a note whether the file carries calibration levels; the file's
loudness and *Normalize*, enabled on the group's last running capture only,
with a hint naming it.  Under the controls, the block's own load and the
path's NAM total as shares of the audio buffer, the total amber above
70 %; a capture at another rate than the output says so, and a load error
is shown here.  The caption names the file and its kind.  *Add block*,
*Remove*, ↑/↓.  *Add block* from the fifth block on asks once more (*This
is a lot of NAM blocks; check the DSP load.  Add one more?*), and 16 blocks
is the maximum.  Under a DSP alarm the sheet names the heavy blocks and
offers *Bypass suggested*.

**Effect**: header *On* / *Bypass*, *Wet* (its default on hover), latency,
state (*Not loaded*, *Active*, *Bypassed*, *Didn't load*), *Editor* (an unopened effect loads before its editor
opens; one whose format has no editor here shows *Controls* and loads for
them), *Reset to defaults*, *Remove*.  Body: the controls with *Find a
control…*, or *This effect draws its own controls*, *reports no controls*,
*is not loaded yet*, *did not load*.  The errors the plugin reported are
listed here.

**Cab**: header *On* / *Bypass*.  The intro says the cabinet sits after the
effects, so the effect list runs between the NAM blocks and the speaker.
Folder field with *Paste* / *Browse*; the list leads with *None* and then
the `.wav` files in the folder, and a pick loads at once.  *Level* (−24 to
+24 dB in 0.1 dB steps), *Low cut* (*Off* or 1–500 Hz in 1 Hz steps) and
*High cut* (*Off* or 1–20 kHz in 100 Hz steps), each with a hover; *Normal*
/ *Invert* polarity.  A note warns when the loaded NAM capture has no
cabinet or already carries one, and a load error is shown here.

**Path**: name, colour, source (*Input* / *Sends*; for the input the 2 × 2
grid and *Stereo* / *Mono*), the sends (*Send to* each return, or on a
return *Send from* each path, *Off* at the bottom), *Path
outputs* L and R, level,
*Pan* (`C`, `L40`; double-click centres it), mute, solo (not on a
return), *Match*: a drag value in dB (±24, 0.1 dB steps, double-click 0),
then *Clear* and the *Match paths…* link.  The link is hidden with only
one path, as the header button is.  The caption says the match is set by
Match paths or dragged, and applied before the fader.  *Duplicate (muted)*
and *Duplicate as double* (disabled on a return or when no path can be
added, the reason on hover), *Apply layout ▸* with *Custom · edited from
Blend clean* when the setup no longer matches one, *Remove*, and on every
output it plays on its latency only; the per-output Match buttons are
gone.

### 6.2 Output sheet

Board 7.

- Header: name, badge, channel count, driver; *Driver panel* (ASIO);
  *Remove* (extra outputs, two-click confirm; the clock output is changed
  in Setup).
- Per-channel meters, level and M for this output.
- Loudness: short-term, momentary and integrated LUFS, the target slider,
  then *Output trim*: a drag value in dB (±12, 0.1 dB steps, double-click
  0), *Learn* (or *Learning…*), *Clear* and *Reset*.  *Learn* measures the
  output for eight seconds and saves the trim so it reaches the target with
  the level fader at 0 dB; nothing moves on its own.  Under the row a note
  says where the value came from: *Learned at −17.0 LUFS*, *Set by hand*
  or *No trim*.  *Reset* clears the readings only.
- The channel map grid.  Under it, the map presets this output offers,
  applied to the path chosen beside them (`MapPreset::available`:
  mono devices get *Mono to all* and *Clear*; 2–3 channels add *Out 1/2*
  and *Swap L/R*; 4 or more add *Out 3/4* and *Out 1/2 + 3/4*), and
  *Metronome on 3/4*, which maps every path to 1/2, the metronome to 3/4
  and *Channels nothing plays* to *Silent*.
- *Channels nothing plays*: *Mono copy* / *Silent*.  A mono device plays
  (L + R) / 2 of whatever is mapped.
- **Paths here**: per path, level here, polarity, trim, and when it arrives
  (*slowest*, *waits 5.5 ms*, *past the limit · plays late*).  *Align paths*
  On / Off with its summary (*Every path here waits for Drive*).  The
  comb-filter and alignment-limit warnings show here and are issues
  anchored to this output.
- Extra outputs: *Bridge buffer* (*Auto* / *Minimum* / *Fixed* and size, or
  *In graph*), its rate, its driver buffer size, the fill, its state and
  dropouts.
- Virtual output: *On* / *Off*; on Windows the VB-Cable state, with *Install
  VB-Audio Virtual Cable, then rescan* when it is missing.

**Adding an output** (the add column) opens a device list with the platform's
rules (`ui/pages/console/add_output.rs`):
- PipeWire clock output: PipeWire sinks only, plus *RigWerk Out*.
- ALSA or another Linux clock: the generic devices.
- Windows: WASAPI devices, with VB-Cable under *Virtual*, and the ASIO
  conflict warning when the clock output is ASIO.
- Elsewhere: *Extra outputs are not available on this platform*.
- Devices already added are shown disabled (*already added*).

### 6.3 Effect browser

Board 3.  Opens from *+ Add effect* (the position is that row) or from an
empty chain.

- Header: *Add to Room*, *after Limiter Stereo · change*.
- Search field, focused on open.  Category chips: *All*, *Favourites*,
  *Recent*, then the categories the scan reports.  A format filter (*VST3*,
  *CLAP*, *LV2*).
- Rows: name (the match in semibold), maker · format · channels, the paths that already use it (*in Room, Drive*), a star for
  favourites, and the scan error when there is one.
- ↑/↓ chooses, Enter adds, Shift+Enter adds and opens its editor.  The
  drawer stays open, the position moved after the new effect, so several
  can be added in a row.
- A notice line above the footer shows what happened: added, could not add
  and why, a bad path, a bundle with more classes.
- Footer: *Add from path*, *Rescan*.
- `effect_favourites` and `effect_recent` preferences
  (`#[serde(default)]`; `sanitize_preferences` drops duplicates and keeps
  the last 10 recent).

### 6.4 Issues drawer

One row per issue: severity, title, up to two lines of detail elided after
the second, the action (*Use Auto buffer*, *Set buffer size to 256*, *Turn
Low latency off*, *Check driver*, …), *Show*, and *Dismiss* for the
warnings that allow it (not the limiter warning).  Filter: *All*, *Warnings*,
*Errors*.  *Show dismissed* at the bottom.

- *Show* closes the drawer and selects the issue's anchor, which also
  carries the marker: `Anchor::{Input, Path(slot), Master,
  Output(id), Setup(section)}` places the marker on that control.  The
  navigation actions map to anchors: `OpenRouting` → `Output(id)`,
  `OpenDevices` → `Setup(Devices)`, `OpenDiagnostics` → the diagnostics
  sheet, `ShowFollower` and `ShowOutput` → `Output(id)`.
- A new issue makes the count pulse once.  A DSP overload raises the banner
  under the title bar (`IssueKey::Dsp`); every other issue stays in the
  drawer and the count.  The banner stays until the error clears or is
  dismissed.
- An error that keeps the bridge from starting or ends a running bridge
  raises the bridge window instead, with the reason in full.  A bridge that
  did not start offers *Open Setup* and *Open diagnostics*; a stopped one
  offers *Rescan* and *Open Setup* after a lost device, *Open diagnostics*
  after a failed callback, or *Open Setup* and *Open diagnostics* after
  another engine error.  *Dismiss*
  closes the window and leaves the row in the drawer, and does not raise it
  again for that error.  A device that went away while no bridge ran keeps
  the banner, with *Rescan* and *Open Setup*.
- An overload that outgrows a native PipeWire low-latency graph offers
  *Restart at N frames*.  It opens a small *DSP buffer* window that
  explains the current and new block and asks before the bridge stops;
  *Keep* holds it until the alarm clears.  It is offered only while Low
  latency is on, the graph force was accepted, and the graph still runs
  below the DSP-safe size; otherwise the action falls back to the safer
  latency control (*Turn Low latency off*, *Use Auto buffer*, or a larger
  output buffer).

### 6.5 Diagnostics sheet

From *Log*.  Tabs:

- *Log*: newest first; *Copy* and *Export* write it oldest first.
- *Performance*: DSP load per path and for the callback (average and peak
  against the buffer time); per path and per effect, how many callbacks were
  skipped or paused out of how many were tried; *Reset*.
- *Latency*: the estimate's parts and the measurement's conditions.
- *Scan*: device and plugin scan notes, restore problems.
- *Status*: engine state, last error.

### 6.6 Measure latency

A small window: *Cable* / *Microphone*; the clock output's mix is
muted while it measures, the test click ignores that output's mute and
level, extra outputs keep playing; progress; then the result with
resolution and conditions, and *Measure again*.

### 6.7 Match paths

*Reference*: a segmented *Target* / *A path*.  *Target* is a LUFS slider
(−30 to −5, default −18); *A path* is one chip per path, and that path
keeps its trim while the others are matched to it.  *Measure* reads *Play
the rig… 4 s* with a warning-coloured progress bar while it runs and
*Measure again* afterwards; every path, muted or not, is measured on its
own, all at once.  A status line says *Measure first.*, *Nothing changes
until Apply.* or *Applied: Clean +2.5 dB…*.  The results table has one row
per path: a tick box, the path's dot and name, the measured LUFS, the
current match, the new match, and the change (*−1.5 dB*); the reference
row says *reference* and shows *—* for its change.  Unheard and too-quiet
rows are unticked, disabled and say why; a muted path is still ticked, as
the meter runs before its gain.  Returns are unticked by default with *a
return follows its sends* and can be ticked.  *Apply* is the
accent button, disabled when no ticked row would change, writes the ticked
trims and leaves the sheet open; *Cancel* writes nothing.  The hint below:
*For paths you switch between. For paths that play together, untick all
but one, or Learn the output afterwards.*

## 7. Theme

### 7.1 Tokens

Both themes define the same tokens.  `ui/theme.rs` holds two `Palette`
values; widgets read the active one, never a literal colour.
Dark surfaces are neutral graphite with cream primary text; light surfaces
are off-white with graphite text.  Copper marks engaged controls.

| Token | Dark | Light | Use |
|---|---|---|---|
| `bg` | `#171819` | `#ecebe7` | console well, window |
| `bar` | `#101112` | `#f6f5f0` | title bar, status bar |
| `strip` | `#202224` | `#fcfbf7` | strips, setup panels |
| `slot` | `#292c2e` | `#efeee9` | chain rows, buttons |
| `well` | `#121415` | `#e3e3de` | meter tracks, scope; the floor's group labels use `text2` |
| `floor_low` | `#0d0f10` | `#d9dad5` | the board's lower tier; never text |
| `sheet` | `#242729` | `#fdfcf8` | sheets, drawers |
| `line` | `#35393b` | `#d7d8d2` | separators |
| `line2` | `#474d50` | `#c1c4bd` | control borders |
| `shadow` | `#090b0c` | `#bfc2bb` | hard edge and drop under a raised control |
| `text` | `#f0e9dc` | `#242625` | primary text |
| `text2` | `#b9b8b2` | `#535953` | secondary text |
| `text3` | `#a19f97` | `#646c64` | labels, hints |
| `led_off` | `#858780` | `#7c847b` | bypassed LED ring, off states |
| `accent` | `#d79459` | `#a35c28` | engaged states, outlines and fills |
| `accent_text` | `#efb77d` | `#8c4a0b` | accent as text |
| `accent_bg` | `#392d23` | `#f3e5d4` | selected fill |
| `warn` | `#ffd45e` | `#7d5400` | warnings, with an icon |
| `error` | `#ff6350` | `#d23f2c` | clip, recording, error icons |
| `error_text` | `#ff8871` | `#b52f1e` | error text |
| `ok_text` | `#b2cc8e` | `#526f36` | OK states as text: a measured result |
| `meter` | `#ded4c2` | `#4a4b46` | meter below −6 dBFS |
| `meter_hot` | = `warn` | = `warn` | meter −6 to −1 dBFS, limiter reduction |
| `path[0..4]` | `#7fb2d6 #c49bd8 #9cc48a #e39aa6` | `#3f7fae #8d5bb0 #5f8f4a #b5566a` | path identity |

- Path colours are *Blue*, *Violet*, *Green*, *Rose*.  Copper is reserved
  for engaged controls and yellow for warnings.
- `theme/tests.rs` checks, in both themes:
  - text tokens (`text`, `text2`, `text3`, `accent_text`, `warn`,
    `error_text`, `ok_text`) against `bg`, `bar`, `strip`, `sheet` and `slot`
    at 4.5:1.  The lowest pair is light `text3` on `bg`, 4.55:1;
  - state colours (`accent`, `led_off`, `meter`, `meter_hot`, paths)
    against `strip` and `slot` at 3:1.  The lowest is the light green path
    colour on `slot`, 3.28:1.
- Control borders (`line2`) are below 3:1 on purpose: buttons are
  recognised by their label and fill, not the border.
- The hardware controls are checked too: cream letters on the matte grip
  at 4.5:1; the caps' 1 pt rim against `bg`, `strip`, `slot` and `sheet`,
  a lit lamp against a dark one, the fader's level line in its slot and
  the meter on its track, each at 3:1.  The grip itself is 2.56:1 on the
  dark strip, so every cap (fader, lit button, knob) carries the rim.

### 7.2 Theme and size

- New preferences, each `#[serde(default)]` and checked in
  `sanitize_preferences`:
  - `theme`: *System* (default), *Dark* or *Light*;
  - `ui_size`: 0.8–1.2, default 1.0.
- RigWerk's preference wins over egui's own saved memory: at start the app
  sets `ctx.set_theme` and `ctx.set_zoom_factor` from it.
- *System* uses `ThemePreference::System`, with dark as the fallback when
  the platform reports nothing.
- Both egui styles are set once (`set_style_of`), so switching is instant
  and never restarts the bridge.
- `zoom_with_keyboard` is turned off; Ctrl++, Ctrl+− and Ctrl+0 change
  `ui_size` instead.
- Plugin editors keep their own look.

### 7.3 Type

- **Barlow** (400, 500, 600) and **IBM Plex Mono** (400, 500), SIL OFL 1.1.
- Licence: the fonts are data shipped beside the program.  egui's
  `default_fonts`, which RigWerk embeds, are already under
  `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0`.  `assets/fonts/`
  holds the TTFs, `BarlowOFL.txt`, `OFL.txt` and a note on source and
  version; the README's licence section names them.
- Embedded with `include_bytes!`.  Barlow uses complete static TTFs
  (104–109 KB per face).  Plex Mono is subset to Latin, Latin-1, General
  Punctuation, arrows and math operators, under 80 KB per face.
  egui's default fonts stay as the fallback: they supply Barlow's arrows
  and symbols missing from either face.  Every family stack must draw all
  UI characters (− · → ↑ ↓ ⇧ ± ≈ Ø ∞ …).
- Static weights, each a named family (`sans`, `sans-medium`,
  `sans-semibold`, `mono`, `mono-medium`).  epaint 0.37 can set variable
  axes (`FontTweak::coords`), but static files are simpler and smaller after
  subsetting.
- Scale (pt at 100 %): 10 micro labels (the tuner gauges, the calibration
  window); 11 grid headers, meter scale; 12 secondary, status bar; 13 body,
  rows; 14 strip names, buttons; 15 title, sheet title; 18 Setup headings;
  22 tuner strings; 32 the measured latency; 44 tuner cents; 104 tuner note.
  The note is the largest text, and 104 pt is what fits its 150 pt readout;
  the type scale's roles are all at 100 % (the interface size zooms them).

### 7.4 Shape and space

- Corners 3 pt (rows, chips), 4 pt (buttons, groups).  No card borders.
- Spacing on a 4 pt grid: 4 inside a control, 8 between controls, 12
  between groups, 12–16 at the window edge.
- Icons are painted on a 16 pt grid with a 1.5 pt stroke.
  No emoji.

## 8. Keyboard

egui already uses Tab and the arrows to move focus, Space and Enter to press
the focused control, and Esc to clear focus.  RigWerk adds only chords,
plus Esc for its overlays:

| Key | Does |
|---|---|
| Ctrl+Shift+M | Mute or unmute the master, from any RigWerk window while no text field has focus.  Plugin editor windows are the plugin's and do not see it. |
| Ctrl+T | Tuner, and back |
| Esc | Closes the innermost: a popup, the measure window, a drawer, *About*, the sheet, then the tuner |
| Ctrl+S / Ctrl+Shift+S | Save session / Save as new session |
| Ctrl+, | Setup |
| Ctrl+F | The effect browser for the selected path |
| Ctrl++ / Ctrl+− / Ctrl+0 | Size up, down, 100 % |
| Alt+↑ / Alt+↓ | Move the focused effect |
| Ctrl+Enter | Open the focused effect's editor |
| Ctrl+Q | Quit (eframe's default, kept) |

Nothing removes on a key: there is no undo.

## 9. Code layout

`AGENTS.md` (Layout, Separation) owns the module map and the dependency
direction.  Two facts it does not state:

- Which screen, sheet and drawer are open lives in `app::screen`, as the
  selected stage lives in `app::chain`.  Pages draw; they do not own that
  state.
- `density.rs` is pure and tested (§5.2).

## 10. Screenshots and tests

The screenshot flags and the README set are in `AGENTS.md` (UI) and
`docs/screenshots/README.md`.  A UI test lives in a `tests.rs` beside the
code it tests and finds controls by their AccessKit labels (§4.5).
