# Board view

The console keeps the mixer. A *Mixer* / *Board* control in the title bar,
shown only on the console, switches the body. The default is *Mixer*,
stored on preferences as `console_board: bool` with `#[serde(default)]`.
Do not bump `PREFERENCES_SCHEMA`. `RIGWERK_PAGE=board` opens the console
on the board; every other page key stays as it is. Screenshot runs that
do not set that key still take the mixer.

The board is the pedal row in `docs/board-preview.html`: one row per path,
input card on the left, master and outputs on the right, cables in the
two gutters. The mock's cable coordinates are approximate. This plan
replaces them with one layout whose ports and strokes share points.

Sheets stay the sheets in `ui/sheets`. The mock's inspector is not a
sheet. The one change: when `Sheet::path()` is `Some`, the sheet's top
border is that path's colour, 2 pt, instead of the 1 pt `line` stroke.
The fill stays `colours.sheet`. The resize drag on the top edge stays.
Diagnostics, scope, match paths and an output sheet have no path, so
they keep the 1 pt `line` stroke.

Dragging stays the chain's dragging. An effect pedal carries
`EffectDrag` and a NAM pedal carries `NamDrag`. A drop calls
`move_plugin` or `move_nam_block`, the same functions the mixer rows
call, including "moving an effect closes its open editor". Built-in
pedals do not drag. Alt+↑ / Alt+↓, the context menu (*Editor*,
*Controls*, *Bypass*, *Move up*, *Move down*, *Remove*), the LED bypass
and the double-click that opens an editor stay. Pitch keeps *On* /
*Bypass* / *Off*.

## What a row contains

Stage order is `chain_stages`. Split that list:

- **Front**, pinned on the upper tier: *Double* and *Pitch* (both
  absent on a return), *Pre EQ*, and *Gate* when its slot is before
  the effects.
- **Middle**, the part that can drop to the lower tier: every NAM block
  in order (an empty stack is still the one *NAM* row), then the
  effects, then *+ Add effect*. Pre and post NAM stay in this group, in
  `chain_stages` order, so a post NAM sits after the effects.
- **Back**, pinned on the upper tier: *Cab*, *Gate* when it sits after
  the effects, *Post EQ*.

A row is one tier when the front, the middle and the back fit in the
path column. Otherwise the front and the back stay on the upper tier
and the whole middle (NAM and effects together, one scroll, not two)
drops to the lower tier. A collapsed row is the header only.

Group labels *Amp* and *Effects* sit on the frame's top edge, in the
padding above the cable. They never share the jack's y.

## Ports

Every cable ends on a port. A port is a point the layout returns. The
stroke's first point is the start port and its last point is the end
port. Nothing is measured a second time from widgets.

Jack y of a pedal is the pedal rect's vertical centre. Jack x is the
rect's left or right. The jack glyph is centred on that point.

| Port | Where |
|---|---|
| Input n | Right edge of the input card, vertical centre of that channel's row |
| Path inlet | Left edge of the path card, jack y of the upper tier when open, vertical centre of the header when collapsed |
| Path outlet | Right edge of the path card, the same y as the inlet |
| Middle in / middle out | Left and right inner edges of the lower well, at the lower tier's jack y. Present only on a two-tier row |
| Master inlet | Left edge of the master card, its vertical centre |
| Master outlet | Bottom centre of the master card |
| Output inlet | Left edge of that output card, its vertical centre |

Inside a tier, pedals share one jack y. The wire from a right jack to
the next left jack is the horizontal segment between those two points.
The lead from the path inlet to the first front jack, and from the last
back jack to the path outlet, are the same y. On one tier the flexible
gap before the back pedals is a longer wire, still those two jacks.

On two tiers the left elbow runs from the last front pedal's right jack
to *middle in*. The right elbow runs from *middle out* to the first
back pedal's left jack. Both are orthogonal with a 14 pt quarter-circle
corner, and both ends are the ports. The lower well scrolls as one
horizontal scroll. At scroll 0 the first middle pedal's left jack is
*middle in*; the elbow does not grow a second joint when the scroll
moves. The stroke stops at the well edge.

## Gutter cables

Left gutter, one cable per input that feeds the path
(`routes[input][0] || routes[input][1]`). A return has no input cable.

Right gutter, one cable from each path outlet to the master inlet.
Every one of those ends on that same point.

A path that sends to a return (gain above off, sender is not a return)
gets a second cable from its outlet to the return's inlet. It leaves
the outlet vertically, in its own lane in the output gutter, drops or
rises to the gap between path rows, crosses that gap to the input
gutter, then runs to the return inlet. The gap is 16 pt so the stroke
sits in its centre and does not touch either card. Both ends are the
ports.

Master to outputs: a vertical bus whose top is the master outlet and
whose bottom is the last output inlet's y. Each output gets a
horizontal stub from the bus x to its inlet, at the inlet's y.

Lanes are vertical tracks in the gutter, one per path, indexed from the
card outward so a path's own vertical run does not cross its neighbour's
horizontal run when the rows are in order. A remaining crossing of a
vertical run through another cable's horizontal run gets a semicircle
hop, radius 5 pt, centred on the intersection, bulging away from the
path cards. The hopped cable is the one in the lane further from the
cards. A vertical run shorter than 16 pt does not hop; that cable takes
the next free lane instead. Shared endpoints are not crossings.

A muted path, or one dimmed because another path is soloed, draws its
cables dashed (`2` on, `6` off) at 0.45 alpha. A live path uses its
colour at `0.55 + 0.45 * peak`, peak the path meter's current 0–1 level.
The stroke width is 3 pt with a round cap. A 6 pt stroke in the bar
colour sits under it, so a cable reads on the background.

## Pedals

96 × 148 pt, 8 pt corners, `slot` fill, `line2` border. Off is a dashed
border and `bg` fill. Selected is the accent outline, the same as a
selected chain row. The nameplate is the stage name. Under it, one
readout box (mono, `text2`) for the value the chain row already shows:
the pitch mark, the gate threshold, the NAM load or *Off*, the effect
latency, the cab name or *Off*. No knob graphic. An LED: filled accent
when on, a ring when bypassed or when *Pitch* is off. A failed stage
uses `error_text` and the existing hover reason. The footswitch toggles
bypass; *Pitch* uses the three-way *On* / *Bypass* / *Off*. *+ Add
effect* is the dashed row the mixer already has, and it opens the
browser. At 32 effects it is disabled with *32 effects is the most*.

The header carries the path colour as a 3 pt cap, the name and its menu
(*Rename*, *Colour*, *Duplicate (muted)*, *Apply layout*, *Remove*), the
*Source* button, *Bypass all* while the row is open and the path has an
effect, the chain latency (`format_ms`, hover *The chain's latency*),
the DSP share, the meter, the level fader, *M* and *S*. Collapse hides
the pedals and keeps the header. *Expand all* and *Collapse all* sit in
the *Paths* header. Collapse is window state, not a preference.

Input, master and outputs keep the controls they have on the mixer
(gain, scope, *Plays*, metronome, limiter, loudness, trim, mute). They
are stacked cards, not vertical strips. Add path and add output stay,
with the same disabled reasons.

## Tests

`src/ui/pages/console/board/geom.rs` is pure. Its tests build a layout
from rects and stage lists and assert:

- Every stroke's endpoints equal its ports, within 0.5 pt.
- Jacks on one tier share a y, and that y is the pedal's vertical centre.
- A two-tier elbow ends on *middle in* or starts on *middle out*.
- Input, path, master and output ports sit on the card edge named above.
- Two cables do not cross except at a hop centred on the intersection,
  or at a shared endpoint.
- A return draws no input cable, and a send cable ends on the return inlet.
- One tier when the row fits, two tiers when it does not, header only
  when collapsed.

`sheet_top_stroke(path_colour, line)` is the border choice, tested for
both arms.

The mixer tests keep passing. A board accesskit frame names *Pitch*,
*Pre EQ*, *NAM*, *Add effect*, *Cab*, *Gate*, *Post EQ*, *M* and *S*.

## Files

- `src/ui/pages/console/board/` — layout, paint, input. `console_page`
  calls `board_page` when the board is on.
- `ui/shell.rs` — the segmented control, and the sheet top border.
- `app/screen.rs` — `console_board`, collapse set, the `RIGWERK_PAGE`
  hook.
- `app/settings/preferences.rs` — the stored bool.
- `docs/ui-spec.md` — §3.3 gains the board. This file goes away in that
  commit: the spec is the one description.

`ui` calls `RigWerkApp` methods. It does not read `engine.shared` or
call `engine.set_*`. New items are `pub(crate)`. No `allow(dead_code)`.

## Order

1. Geometry, the view flag, and cables drawn from that geometry.
   Pedals may be plain rects. The mixer stays the default.
2. Pedal, header, input, master and output paint. Scroll and collapse.
3. Drag, sheets, the path-colour top border, the stored preference,
   the spec. Delete this file.
