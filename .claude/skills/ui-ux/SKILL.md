---
name: ui-ux
description: RigWerk's UI/UX method. Use for any change to src/ui, the theme, a user-visible string (UI, hover, issue, log, README), or docs/ui-spec.md.
---

# RigWerk UI/UX

`docs/ui-spec.md` is the contract: layout, words, theme, scaling, keyboard.
Read the section you are changing before you draw.  This file is the method
around it: precedence, what to check, where a change goes.

## Authority

- The spec wins over mockups and over the code.  When they disagree, one of
  them is wrong: fix it in the same commit.
- The spec describes the build.  A decision that is not implemented lives
  in `docs/open-items.md` until the PR that lands it; never write a target
  in the present tense.
- The glossary (§2.1) is binding for every string a person reads.  A new
  concept that could be confused with an existing one gets a row.
- The spec states the rules.  Do not restate one here or in a second doc;
  point at its section instead.

## Before you draw

1. Which screen or sheet, and which of its states: nothing yet, scanning,
   running, failed.  The console and Setup name the next action in each.
2. The width: what the surface does at 1040 × 700 (title bar §3.1, console
   §5.2).
3. For every control: what it changes, its label, its hover, its AccessKit
   label, and, if it can be disabled, the reason on hover.
4. Where the value lives: the preference field, its `sanitized`, the app
   field, the engine setter, the widget.  No UI-local copy.

## Review order

1. Does the spec already decide it?  Follow it, or edit the rule.
2. Strings against §2.1 and §2.2.
3. States and disabled reasons.
4. Tokens only; a new size is a role in §7.3, never a raw number.
5. Focus versus selection, labels, unique ids in loops (§4.5).
6. Cost in the frame: no sort, parse, allocation over a list or texture
   load; repaint on change, not every frame; `show_rows` for long lists.
7. Layer: `app/` holds state and engine calls, `ui/` draws.  A page calls
   a `RigWerkApp` method and never reads `engine.shared` (enforced).
8. Proof: a test in the nearest `tests.rs` that finds the control by its
   label and asserts what the user sees.  A token change runs the theme
   contrast test.  A changed screen updates `docs/screenshots/README.md`.

`src/tests.rs` already enforces the banned glossary words, literal colours,
`ui` reaching the engine, and a layer naming the one above it.