# Plugin host review: VST3, CLAP, LV2

Review snapshot at `8aa00dbb` (`master`, 2026-12-06). Read-only; no code changed.
File and line references are at this commit and will drift. This is not the
live open-items list; `docs/open-items.md` remains that list.

Follow-up: [validation, fixes and final dispositions](plugin-host-fix-plan.md).
Findings 1–7 and 9–11 were addressed in Phases 1–4. Finding 8 was a
documentation mismatch; Phase 5 removes the inaccurate full-read promise.
The channel-layout policy in finding 12 is retained and recorded in
[the live known limits](open-items.md#known-limits). The findings below
describe the original snapshot, not the current defects.

Scope: `crates/rigwerk-plugins` and the plugin-facing app layer
(`src/app/plugin_gui.rs`, `src/app/plugins.rs`,
`crates/rigwerk-audio/src/path/plugins.rs`,
`crates/rigwerk-audio/src/shared.rs`).

## Verdict

The audio-side design holds. The chain runtime hands slots back to the UI
thread, the audio thread never loads, locks, allocates or destroys a plugin,
and the pause handshake's force/quiet race is a correct Dekker pair. No
high-severity allocation, lock or lifetime defect was found in the sample
path.

The defects are at host-protocol edges: VST3 state restoration reports success
when the plugin refused it, one CLAP host callback is dead, CLAP's active flush
ignores `CLAP_PARAM_REQUIRES_PROCESS`, the LV2 scan follows `rdfs:seeAlso`
outside the bundle, and CLAP GUI close/visibility state is not reset.

## Evidence

Run at `8aa00dbb`:

```text
cargo test -p rigwerk-plugins --locked
    283 passed; 0 failed

cargo clippy -p rigwerk-plugins --all-targets --locked -- -D warnings
    Finished (no warnings)
```

`RIGWERK_VST3_FIXTURES` and `RIGWERK_LV2_FIXTURES` were unset. The VST3 and
LV2 fixture tests returned without loading a plugin, so this review has no
real-plugin or hardware evidence. The plugin editors were not exercised.

## Findings

| # | Severity | Area | Finding |
| --- | --- | --- | --- |
| 1 | Medium | VST3 state | Restore/save treat refusal or `kNotImplemented` as success |
| 2 | Medium | CLAP host | `request_process` is stored and never read |
| 3 | Medium-low | CLAP parameters | `CLAP_PARAM_REQUIRES_PROCESS` is ignored by the idle flush path |
| 4 | Medium-low | LV2 scan | `rdfs:seeAlso` can read outside the bundle with no size cap |
| 5 | Medium-low | CLAP editor | `was_destroyed` is ignored and GUI flags leak into the next window |
| 6 | Low | CLAP lifecycle | A restart requested during `activate` is never settled |
| 7 | Low | Editors | VST3 editor windows are titled `… - CLAP` |
| 8 | Low | VST3 controls | `apply_parameter_changes` says the caller does a full read; it does not |
| 9 | Low | CLAP load | Parameter metadata and count are not validated |
| 10 | Low | Preferences | Plugin mix/parameter values are not checked for finiteness |
| 11 | Low | LV2 load | The load-time worker drain is unbounded |
| 12 | Low | Channel layout | VST3 refuses a wide main bus; CLAP and LV2 truncate it |

### 1. VST3 state restore and save treat refusal as success

`vst3/controller.rs:132-134`, `:348-384`, `:668-692`

`ok_or_absent` accepts `kNotImplemented` for `IComponent::setState`. The results
of `IEditController::setComponentState` and `IEditController::setState` are
discarded. `restore_state` returns `true` even when the plugin refused the
blob.

That makes `state_loaded` true, so `Restore::params(state_loaded)` asks
`params_to_restore` (`plugins/load.rs:107-151`) to skip every saved parameter
the blob's snapshot names. A plugin that refused the state loads at its
defaults for those parameters, and `state_current`
(`vst3/controller.rs:263`) is true, so no recapture is scheduled.

The save side conflates a failure with “no controller state” in the same way:
`controller.getState` that is not `kResultOk` becomes `controller: None`
(`:682`), and the partial blob is treated as current. The component failure
path marks the state dirty; the controller path does not. The no-blob branch
also calls `setComponentState` with an empty stream when `getState` was only
`kNotImplemented` (`:361-364`).

Fix: only `kResultOk` counts for restoring or saving the component and the
controller. On refusal return `false` or `Err`, so the saved parameters are
re-applied and the capture is retried. CLAP and LV2 already report this
correctly.

### 2. CLAP `request_process` is a dead host function

`clap/host.rs:183`, `:465-469`, `clap/instance.rs:890`

`host_request_process` stores `process_requested`; no code reads it. CLAP
defines the callback as “request the host to activate and start processing the
plugin … useful if you have external IO and need to wake the plugin from
sleep”. A plugin that follows the CLAP parameter advice (`request_flush()` or
`request_process()`) gets no effect from the second call.

The processor also ignores `CLAP_PROCESS_SLEEP`: `ClapProcessor::process` only
checks for `CLAP_PROCESS_ERROR` (`clap/processor.rs:304-313`).

The flag must be consumed: wake or flush the plugin, start processing when the
stream is running, or return `false` from the callback so the plugin knows the
request cannot be honored. Advertising a function and silently dropping it is
worse than a clear refusal.

### 3. CLAP `CLAP_PARAM_REQUIRES_PROCESS` is ignored by the idle flush path

`clap/instance.rs:59-79`, `:450-472`, `:715-764`;
`clap/processor.rs:37-55`

`ClapParam` keeps `id/name/min/max/default/step_count/read_only`; `flags` are
read only for stepped, enum, readonly and hidden. `CLAP_PARAM_REQUIRES_PROCESS`
says a change “requires to be done via `process()` if the plugin is active”.

`send_values` takes a direct path when the plugin is active and the pause
handshake is idle: it calls `flush_values` -> `params.flush`. That path is
reachable before the first audio block and after a restart pause, so the plugin
is active but not processing. A value for a `REQUIRES_PROCESS` parameter then
reaches the plugin through `flush` instead of `process`.

Fix: store the flag in `ClapParam`, never direct-flush such a value, and leave
it queued for the next process block. If no stream runs, leave it pending
rather than reporting it applied.

### 4. The LV2 scan reads `rdfs:seeAlso` outside the bundle and has no size cap

`lv2/scan.rs:169-189`, `lv2/ttl.rs:53-57`

`read_bundle` follows every `rdfs:seeAlso` file URI with `std::fs::read`.
There is no containment check and no size cap. `native_binary` deliberately
checks `path.starts_with(bundle_root)` (`lv2/module.rs:315-337`), so the binary
is contained, but the metadata files are not. VST3 caps `moduleinfo.json` at
`MAX_MODULE_INFO_BYTES` (`vst3/scan.rs:16-17`); LV2 has no equivalent. The
loader uses the same `read_bundle`, so a saved effect load can read the same
paths on the UI thread.

Consequences:

- A bundle can make the automatic background scan read any local file whose URI
  it names. A file that parses as Turtle can inject names, vendors or
  parameters into the browser row.
- A `seeAlso` to a huge file, or to a device such as `/dev/zero`, makes the
  scan thread read until it runs out of memory or is killed. The browser stops
  waiting at its deadline, but the detached thread keeps running.

Apply the `bundle_root` containment and a TTL byte limit (and check the scan
deadline inside the parse loop). This is the one scan path that reads
untrusted metadata without the protections the other hosts use.

### 5. CLAP GUI close and visibility state is not reset

`clap/host.rs:591-595`, `clap/gui.rs:165-181`, `:321-334`,
`src/app/plugin_gui.rs:419`, `:434-444`

`host_gui_closed` discards `was_destroyed`. The CLAP header says a
`was_destroyed == true` callback means the GUI is gone and the host must call
`clap_plugin_gui->destroy()` to acknowledge. `close_editor` always calls
`hide()` and then `destroy()`, so teardown can call `hide` on a destroyed GUI.

The per-instance GUI flags (`gui_closed`, `gui_visibility`, `gui_resize`,
`gui_hints_changed`) are not cleared when an editor opens. A show, hide, resize
or close request made while no host window existed is applied to the next
window. A stale hide or close can hide or close an editor immediately after it
opens. For a floating editor, `take_gui_visibility` is never reached at all
because the service returns before the frame branch.

Fix: clear the GUI flags in `prepare_editor` (or when attaching), pass
`was_destroyed` through so teardown skips `hide` for a destroyed GUI, and
return `false` from show/hide when no window can be shown or hidden.

### 6. A CLAP restart requested during `activate` is never settled

`clap/instance.rs:428-435`, `:823-853`

VST3 settles the analogous flag: `reactivate` drops `kLatencyChanged` raised
inside `setActive` (`vst3/controller.rs:718-723`), and `settle_restart_flags`
handles the load case (`:273-286`). CLAP's `restart` deactivates, reactivates
and re-reads latency, but it does not clear `RESTART_ACTIVATION` raised during
`activate`. A plugin that calls `request_restart` on every activation is
restarted every UI frame, with at most one audio block between restarts.
A request from `init` is harmless (one extra restart); an activation-time
request has no settle and no loop bound.

Fix: after serving a restart, drop or requeue the activation bit raised during
the call, mirroring VST3.

### 7. VST3 editor windows are titled `… - CLAP`

`src/app/plugin_gui/x11.rs:77`, `src/app/plugin_gui/win32.rs:231`, `:248`;
used by `src/app/plugin_gui.rs:261-264`

Both native frames hardcode the suffix `format!("{title} - CLAP")`. A VST3
editor opened through `Vst3GuiWindow` therefore says “AGain - CLAP”. The
Windows window class and the “Could not create a window for the CLAP
interface” error text are CLAP-specific too.

Pass the final title (or a format suffix) into the frame, or give the frames
neutral class and error text.

### 8. `apply_parameter_changes` asks for a full read that never happens

`plugins/load.rs:22-50`, `vst3/controller.rs:775-797`

The helper returns `false` when a change names an id missing from the views,
and its doc says the caller then does a full read. The only production caller,
`Vst3Controller::apply_edits`, ignores the result and does not refresh. The
edit is still queued if `ParamIds` knows the id, so the value may reach the
processor while the host's control list stays stale until a title rescan or a
reload.

Use the return to call `refresh_parameters` (or mark a reload), or remove the
promise from the helper.

### 9. CLAP parameter metadata and count are not validated

`clap/instance.rs:570-607`; `clap/processor.rs:46-55`

`scan_parameters` takes `count`, `min_value`, `max_value` and `default_value`
straight from the plugin. The CLAP header requires finite min/max and a default
inside that range, but the host does not enforce it. A non-compliant plugin can
produce NaN native values in `ClapRange::denormalise`, which the idle flush
path can then send as parameter events.

The host also has no cap on the parameter count. A huge `count` makes the load
loop over `get_info` and grow the cached list without bound, unlike the caps on
audio ports (`MAX_AUDIO_PORTS`, `MAX_PORTS`). Apply a parameter limit and
validate ranges at the boundary. VST3 uses normalized values and LV2 already
rejects non-finite bounds (`lv2/ports.rs:640-660`); CLAP is the outlier.

### 10. Plugin mix and parameter values from preferences are not checked

`plugins/slot.rs:56-65`, `:71-78`; `src/app/settings/path_pref.rs:233-240`

`SlotControls::new` does `pref.mix.clamp(0, 1)`, while `set_mix` maps NaN to
1.0. Preference sanitization only repairs an empty plugin name; it does not
sanitize `PluginPref.mix` or `PluginPref.params`. A corrupted save can leave an
effect with a NaN mix (never wet, because `mix > 0.0` is false) until the mix
slider is moved, and can push non-finite values into the VST3 controller.
Sanitize these at load, in `sanitize_preferences` or in `PluginPref`.

### 11. The LV2 load-time worker drain is unbounded

`lv2/instance.rs:369-383`; `lv2/worker.rs:585-618`, `:464-495`

`Lv2Instance::load_descriptor` drains worker requests with
`drain_requests`, which loops while `request_pending`. A plugin whose `work`
schedules another request every time blocks the UI thread at load forever.
Teardown already bounds the equivalent loop with `TEARDOWN_ROUNDS` (`finish`);
use the same bound at load.

### 12. Channel layout differs between the three hosts

`vst3/controller.rs:539-544`; `clap/ports.rs:58-108`;
`clap/processor.rs:263-272`; `lv2/ports.rs:876-877`, `:929-954`

VST3 refuses a main bus that is not mono or stereo. CLAP and LV2 accept a
wider main bus: CLAP's `ClapProcessor::process` fills only the first two
channels of the main port, and LV2's `PortBuffers` truncates `audio_inputs`
and `audio_outputs` to two. The extra channels stay silent and the extra
outputs are ignored.

The rows are still listable (`PluginCandidate.channels` becomes `None` for a
layout the app does not recognise), so a user can load an effect whose output
does not match its declared layout. Refuse such a plugin with a `scan_error`,
as VST3 does at load, or state the truncation on the row.

## What holds

- **Slot ownership and teardown.** `ChainHome`/`ChainLease`
  (`plugins/chain.rs:418-495`), the command and return queues, `release_slot`,
  `SlotPark`, and the stranded-slot leak are coherent. A slot that leaves the
  runtime is handed back through the queue and destroyed on the UI thread; a
  block that never returned is leaked, never stopped or freed.
- **Real-time discipline.** The chain applies commands at the start of a
  block; `process_slot`, the parameter transfers and the three processors
  allocate no memory and take no blocking lock. The VST3 bus buffers, CLAP
  event buffer, LV2 port buffers and worker rings are sized at load.
- **Pause handshake.** The `SeqCst` Dekker between `begin_block`, `force` and
  `quiet` (`plugins/pause.rs:89-111`, `:226-240`, `:286-341`) is correct, the
  `PAUSE_STALL` force-stop is safe, and `PAUSE_STRANDED` matches the leak
  policy.
- **Parameter paths.** The SPSC queues and overflow slots
  (`plugins/queue.rs`, `plugins/transfer.rs`) keep the newest value per
  parameter, and the retry paths only advance the applied count for a block
  the plugin accepted. The snapshot and reset logic in `params_to_restore` is
  sound.
- **Module lifetime.** The VST3 `Weak` registry, the CLAP user count, the LV2
  module handle and the per-format destruction order (controller/instance
  before module exit) are correct.
- **Editor ownership.** The UI lock is only held for plugin main-thread calls.
  The editor window keeps a handle so the view outlives the slot, and slots
  and views are detached before their instances go.
- **Scan safety.** The automatic CLAP library scan runs in a child process
  (`clap/scan.rs:160-298`); VST3 and LV2 do not load binaries on the automatic
  path. The `rdfs:seeAlso` gap in finding 4 is the exception.

## Not verified

- No real VST3, CLAP or LV2 plugin was loaded. The fixture tests are no-ops
  without `RIGWERK_*_FIXTURES`.
- No editor was opened by hand on X11, Wayland/XWayland or Windows.
- No hardware, PipeWire graph, ASIO driver or latency measurement was run.
- Findings 1-6 have no automated test. The VST3 fixture editor test covers
  open/reload/close, not a refused state restore or a reopened CLAP editor.

## References

- CLAP headers: `clap/include/clap/host.h` (`request_process`),
  `clap/include/clap/ext/gui.h` (`closed`, `request_show`/`request_hide`),
  `clap/include/clap/ext/params.h` (`CLAP_PARAM_REQUIRES_PROCESS`,
  `rescan`, `request_flush`).
- CLAP process status: `clap/include/clap/process.h`.
- Repo policy for plugin work: `AGENTS.md`.
