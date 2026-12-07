# Plugin host validation and fix plan

Initial validation: 2026-12-06 at `8c9a2a5c` on `docs/plugin-host-review`.
[The review](plugin-host-review.md) remains a snapshot; the execution record
and dispositions below track the fixes. `open-items.md` is the live
limitations list. The original validation table is retained for context.

## Execution

- Phase 1: complete. Implementation and full-phase reviews settled; formatting,
  full clippy and full tests passed (2,175 passed, four hardware tests ignored).
  Metadata budgets cover raw files, expanded triples, parameter tables and
  browser rows. Unix symlink tests and real fixtures were not exercised locally.
- Phase 1 PR: [#177](https://github.com/sreichholf/rigwerk/pull/177).
- Phase 2: complete on `plugins/preserve-saved-plugin-state`, stacked on
  Phase 1. Implementation and full-phase reviews settled. Formatting, full
  clippy and full tests passed (2,189 passed, four hardware tests ignored);
  18 real VST3 fixture tests and the AGain Windows editor test passed.
  The native refusal test verifies saved gain in rendered audio; the fake
  matrix verifies protocol results and parameter delivery.
- Phase 3: complete on `plugins/complete-clap-requests`, stacked on Phase 2.
  Implementation and full-phase reviews settled. Formatting, full clippy and
  full tests passed (2,205 passed, four hardware tests ignored); 18 real VST3
  fixture tests and the AGain Windows editor test passed. CLAP regressions
  cover requests, flagged delivery, retries, capture races and restarts; chain
  tests verify dry output and zero heap calls across all bypass modes.
  Real CLAP and Linux runtime checks were not run in Phase 3.
- Phase 4: complete on `plugins/repair-editor-lifecycle`, stacked on Phase 3.
  Implementation and full-phase reviews settled. Formatting, full clippy and
  full tests passed (2,221 passed, four hardware tests ignored); the Windows
  GNU check passed. Windows checks include 18 real VST3 fixture tests, the
  AGain editor, and native title/visibility checks. Linux passed 110 CLAP
  tests and the real ZamEQ2/Xvfb editor and title check; fake floating
  visibility passed in a pure-Wayland environment. No usable native Wayland
  fixture or Linux VST3 bundles were available.
- Phase 5: complete on `plugins/close-host-review`, stacked on Phase 4.
  No reachable missing-view defect was found in the VST3 edit path; the
  inaccurate promises are removed from the helper and its test. Channel
  handling is retained, and remaining limits are recorded in `open-items.md`.
  Implementation and full-phase reviews settled. Formatting, full clippy
  and full tests passed (2,221 passed, four hardware tests ignored); 34
  VST3 controller consumer tests and both channel-selection checks passed.
- Open one PR per completed phase; dependent phases use stacked branches.

## Final dispositions

| Findings | Disposition | Evidence |
| --- | --- | --- |
| 4, 9, 11 | Addressed in [Phase 1](https://github.com/sreichholf/rigwerk/pull/177) | Metadata containment and budgets; validated CLAP parameter tables; bounded LV2 worker passes. One native callback can still fail to return. |
| 1, 10 | Addressed in [Phase 2](https://github.com/sreichholf/rigwerk/pull/178) | Refused VST3 state falls back to saved controls; transient save failures retain the previous blob; preference values are sanitized. |
| 2, 3, 6 | Addressed in [Phase 3](https://github.com/sreichholf/rigwerk/pull/180) | Requested and flagged CLAP work reaches processing, including skipped effects; activation-time restart requests are settled. |
| 5, 7 | Addressed in [Phase 4](https://github.com/sreichholf/rigwerk/pull/181) | Editor teardown and callback generations, floating visibility and native format titles. |
| 8 | Documentation corrected in Phase 5; no refresh path added | Views and transfers share the fixed ID table. Unknown edits are rejected; changed IDs request reload. Existing consumer tests cover edit delivery, value refresh and changed-ID reload. |
| 12 | Compatibility policy retained | VST3 requires mono/stereo main buses; CLAP and LV2 adapt to the first two main channels. Wider-layout rejection or browser labeling requires a separate compatibility decision. |

## Initial claim validation

Paths below are relative to `crates/rigwerk-plugins/src/` unless prefixed
with `src/app/`. Confirmed means source-checked, not reproduced with a real
plugin.

| Review | Verdict | Evidence and correction |
| --- | --- | --- |
| 1 | Confirmed, narrow the fix | `vst3/controller.rs::restore_state` accepts component `kNotImplemented` and ignores controller restore results; `plugins/load.rs::Restore::params` then suppresses saved values. `save_state` collapses every controller error into absence. However, optional controller state may legitimately be unimplemented: distinguish absence from failure rather than requiring every call to succeed. |
| 2 | Confirmed dead flag; impact is conditional | `clap/host.rs::host_request_process` only stores `process_requested`; there is no reader. Wet effects already process each block, so they need no wake. Skipped effects use `plugins/handle.rs::LoadedPlugin::run` and only flush queued/requested parameter work. The callback returns `void`, so the review's proposed `false` response is impossible. Ignoring `CLAP_PROCESS_SLEEP` alone does not demonstrate lost work. |
| 3 | Confirmed, wider than reported | `clap/instance.rs::scan_parameters` drops `REQUIRES_PROCESS`; `send_values` can flush active values directly. Also, `clap/processor.rs::flush_if_queued` sends queued values through flush when bypassed or at zero mix. Fixing only the UI path leaves the defect. |
| 4 | Confirmed | `lv2/scan.rs::read_bundle` follows file URIs without containment; `lv2/ttl.rs::load_file` reads the whole file and grows the triple store without a budget. A scan timeout does not cancel that read. The binary loader's lexical `starts_with` check is not sufficient protection against symlink escape. |
| 5 | Confirmed | `clap/host.rs::host_gui_closed` discards `was_destroyed`; `clap/gui.rs::close_editor` always hides before destroying. `prepare_editor` does not reset request flags. `src/app/plugin_gui.rs::ClapGuiWindow::service` returns for floating windows before consuming visibility requests. Show/hide callbacks accept requests without an open editor. |
| 6 | Confirmed | `clap/instance.rs::restart` reactivates without settling activation requests raised by that call. `service` consumes the old request before restarting, leaving a new one for the next frame. VST3 already settles its analogous latency flag. |
| 7 | Confirmed | `src/app/plugin_gui/x11.rs` and `win32.rs` append ` - CLAP` to titles shared with the VST3 editor path. Windows also has CLAP-specific error text. |
| 8 | Confirmed documentation mismatch; narrower behavior claim | `vst3/controller.rs::apply_edits` ignores `plugins/load.rs::apply_parameter_changes`' result. There is no `refresh_parameters` helper. Normal view construction uses the same fixed ID table as the transfer, and `service` already handles title rescans and requests a reload for changed IDs. A compliant plugin causing stale views through this exact path was not established. |
| 9 | Confirmed | `clap/instance.rs::scan_parameters` has no count cap or finite/ordered range/default validation. `clap/processor.rs::ClapRange::denormalise` uses those values directly. Finite endpoints can also produce a non-finite span. |
| 10 | Confirmed | `plugins/slot.rs::SlotControls::new` preserves NaN through `clamp`; `set_mix` repairs it. `src/app/settings/path_pref.rs::PathPref::sanitize` only repairs plugin names. Saved parameter values can reach native conversions unchecked. |
| 11 | Confirmed, broader than reported | `lv2/worker.rs::drain_requests` drains until empty even if each `work` enqueues another request. Load calls it synchronously. The normal worker and teardown use it too: `finish`'s outer `TEARDOWN_ROUNDS` cannot bound an inner drain that never returns. |
| 12 | Confirmed policy difference; defer rejection | VST3 rejects wide main buses in `vst3/controller.rs`; CLAP explicitly supports first-two-channel handling in `clap/ports.rs`, and LV2 truncates main channels in `lv2/ports.rs`. This is existing behavior, not an accidental buffer-layout mismatch. Rejecting these effects would change compatibility. |

Additional correction to #1: `PluginHandle::wants_capture` checks both
`state_stale` and the shared dirty flag. Existing component save failures
already retry because they re-mark that flag; controller failures do not.
Component `kNotImplemented` also re-marks it, causing unsupported state to retry.
Verify the actual handle predicate and preservation of the last good blob.

Protocol checks: [CLAP host callbacks](https://github.com/free-audio/clap/blob/main/include/clap/host.h),
[parameter rules](https://github.com/free-audio/clap/blob/main/include/clap/ext/params.h),
[GUI lifecycle](https://github.com/free-audio/clap/blob/main/include/clap/ext/gui.h),
and [Steinberg's controller defaults](https://github.com/steinbergmedia/vst3_public_sdk/blob/master/source/vst/vsteditcontroller.cpp).
The SDK defaults return `kNotImplemented` for controller state methods;
component restoration and optional controller persistence need separate policies.

## Phase 1: Bound metadata and worker work (#4, #9, #11)

- LV2: canonicalize the bundle and metadata targets, reject escapes and
  non-regular files, and bound reads at the reader rather than trusting file
  size alone. Bound total bundle bytes, file count and triples; check a shared
  deadline during parsing for both scan and load. Define limits in the code
  and pin their boundaries in tests. This is resource control, not a sandbox
  against a concurrently modified filesystem.
- CLAP: cap the declared count before iterating. Reject invalid IDs/duplicate
  IDs and invalid ranges/defaults with a load error; apply the same validation
  on rescan. Keep fixed-value parameters usable and ensure conversions remain
  finite, including extreme finite endpoints.
- LV2 worker: cap requests inside each drain, not just teardown rounds.
  Bound total load/teardown work; leave ordinary worker leftovers queued so
  other instances get a turn. Define failure/leftover handling at each caller.
- Proof: traversal and symlink escape, oversized manifest and linked TTL,
  aggregate budget exhaustion, invalid CLAP metadata, and a worker that
  directly schedules another request. Exercise load, worker fairness and
  teardown. A bound cannot interrupt one plugin callback that never returns;
  no timeout may free an instance underneath it.

## Phase 2: Preserve saved sounds (#10, #1)

- Sanitize plugin mixes and normalized saved parameters at the preference
  boundary. Use the existing NaN mix fallback, clamp finite values, and drop
  non-finite parameter overrides. Include state parameter snapshots in the
  policy; keep opaque state bytes intact. Make direct slot construction agree
  with `set_mix` without creating another preferences type.
- Require actual success for component blob restoration. Handle separate
  controller synchronization and supplied controller blobs explicitly; fall
  back to saved parameters when restoration is refused.
- Keep an unimplemented optional controller save distinct from an actual
  failure. Preserve the last good blob on failure and make transient failures
  retryable through `PluginHandle::capture_state`, without endless retries for
  permanently unsupported state.
- Proof: fake component/controller result matrix, parameter fallback audible
  through the processor, component-only round trip, supplied controller blob
  refusal, transient save failure followed by recovery, and damaged preference
  values. No preference schema bump is expected.

## Phase 3: Complete CLAP request handling (#2, #3, #6)

- Carry `REQUIRES_PROCESS` into the immutable processor parameter table.
  Active flagged changes must reach `process`, including queued changes on
  bypass/zero-mix paths. Inactive flush remains legal. Preserve event ordering,
  overflow retry and applied counters; pending work must defer state capture.
- Consume `request_process` on the next eligible audio block. For a skipped
  effect, use preallocated scratch audio and discard its output so host bypass
  and dry output remain intact. Coalesce requests; preserve requests raised
  inside a call for a later block. Keep work pending while the bridge is
  stopped; do not start a device from a plugin callback or revive a failed,
  stranded or reload-pending instance. A flush alone does not fulfill a request
  for audio processing.
- Settle activation requests synchronously satisfied by restart while retaining
  other restart reasons. Keep pause/quiet ownership unchanged.
- Proof: direct idle edit, normal wet block, bypass, zero mix, no running
  stream then resume, mixed flagged/unflagged batches, full event buffer,
  callback during processing, and restart on every activation. Verify dry
  output, finite work per block, applied counts and allocation guard checks.
- Dependency: Phase 1's validated metadata table. Implement request handling
  and flagged delivery together; a UI-only flush fix is incomplete.

## Phase 4: Repair editor lifecycle (#5, #7)

- Track destroyed-close state until teardown; acknowledge with one destroy
  without calling hide on an already destroyed GUI. Reset pending requests
  before creating a new editor so callbacks during creation remain valid.
- Reject show/hide requests without an available editor and consume accepted
  requests for floating as well as embedded editors. Clear state after failed
  creation/attachment and close; keep window ownership in `app`.
- Pass the final format-aware title into native frames and use neutral Windows
  class/error wording.
- Proof: ordinary and destroyed close, close/reopen with stale requests,
  callbacks during create, failed attach, floating show/hide, and VST3/CLAP
  titles. Run native editor smoke checks on Windows and Linux/X11; retain
  floating Wayland coverage where available.

## Phase 5: Resolve the remaining review items (#8, #12)

- #8: remove the inaccurate full-read promise. Use the existing rescan/reload
  policy if a fake-plugin test demonstrates a reachable missing-view case;
  never rebuild processor ID tables while processing. Otherwise keep this a
  documentation correction rather than add speculative refresh machinery.
- #12: retain current channel handling pending an explicit compatibility
  choice. Options are to label first-two-channel adaptation or to reject wide
  main layouts consistently. Neither is counted as an agreed fix here.
- Reconcile the review's conclusions with this validation and update
  `open-items.md` only for limits that remain after implementation.

Phases 1 and 2 can be separate logical changes. Phase 3 follows metadata
validation; Phase 4 is independent. Phase 5 closes the review after those fixes.

## Verification and completion

Initial validation at `8c9a2a5c`:

- `cargo test -p rigwerk-plugins --locked`: 283 passed; doc tests passed.
- `cargo clippy -p rigwerk-plugins --all-targets --locked -- -D warnings`: passed.
- No `RIGWERK_*` fixture variables were set. Real-plugin fixture tests returned
  early. No editor or hardware was exercised, and no new defect reproduction
  tests were written during this documentation task.

The review's positive ownership and pause claims are consistent with the
paths inspected and the existing tests. These checks do not prove absence of
all allocation, lock or lifetime defects or constitute formal verification.

For each implementation change, first reproduce the relevant defect in the
adjacent `tests.rs`, then run its filtered `cargo test --locked <filter>`.
Completion requires the repository gates:

```text
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
```

CI also compiles ignored hardware tests and builds release. Exercise real
VST3 fixtures on Windows/Linux and LV2 fixtures on Linux with their environment
variables set; absent fixture runs are not acceptance evidence. Verify editor
changes on the native surfaces. Keep each logical change in one commit and
record any unavailable platform/fixture check explicitly.
