use crate::app::devices::{
    device_restore_note, restore_device, restore_extra_output, restore_input, DeviceRestore,
    InputGroup,
};
use crate::app::settings::{
    bridge_buffer_from_pref, bridge_buffer_to_pref, sanitize_session, PathPref, Session,
};
use crate::app::LogTone;
use crate::app::RigWerkApp;
use rigwerk_audio::WasapiOutputMode;

/// Compares the session fields that affect the live setup on this platform.
fn setup_key(session: &Session) -> String {
    let mut session = session.clone();
    session.note.clear();
    if !cfg!(target_os = "windows") {
        session.wasapi_output_mode = None;
    }
    session.clock_output.click_mask = 0;
    for extra in &mut session.extra_outputs {
        extra.settings.click_mask = 0;
    }
    ron::ser::to_string(&session).unwrap_or_default()
}

impl RigWerkApp {
    pub(crate) fn capture_session(&self) -> Session {
        let input = self.active_input().clone();
        let output = self.selected_output().clone();
        let (paths, order) = self.saved_paths();
        let (clock_output, extra_outputs) = self.saved_devices(&order);
        Session {
            name: self.session_name.trim().to_owned(),
            note: format!("{} → {}", input.backend, output.backend),
            input: input.name,
            input_id: input.id,
            input_backend: input.backend,
            output: output.name,
            output_id: output.id,
            output_backend: output.backend,
            rate: self.sample_rate,
            buffer: self.buffer_size,
            output_rate: self.output_rate,
            output_buffer: self.output_buffer,
            input_gain: self.input_gain,
            output_gain: self.output_gain,
            input_channels: self.input_channels,
            mute: self.mute,
            drift: self.drift,
            low_latency_output: self.low_latency_output,
            wasapi_output_mode: Some(if cfg!(target_os = "windows") {
                self.wasapi_output_mode
            } else {
                WasapiOutputMode::from_low_latency(self.low_latency_output)
            }),
            bridge_buffer_mode: bridge_buffer_to_pref(self.bridge_buffer_mode),
            bridge_buffer_ms: self.bridge_buffer_ms,
            match_paths: self.saved_match_paths(&order),
            paths,
            clock_output,
            extra_outputs,
            // The metronome stays a preference: applying a session does not
            // retune it.
            ..Session::default()
        }
    }

    /// Marks the cached edited flag stale after a stored field changes.
    pub(crate) fn touch_session(&mut self) {
        self.session_revision
            .set(self.session_revision.get().wrapping_add(1));
    }

    pub(crate) fn session_edited(&self) -> bool {
        let revision = self.session_revision.get();
        // An open editor can change a value without reporting it, so its
        // frame always compares again.
        if self.plugin_gui.is_none() {
            if let Some((cached, edited)) = self.session_edited_cache.get() {
                if cached == revision {
                    return edited;
                }
            }
        }
        let edited = self.compare_session();
        self.session_edited_cache.set(Some((revision, edited)));
        edited
    }

    /// Captures the setup and serialises both sides: on a cache miss, or while
    /// a plugin editor is open.
    fn compare_session(&self) -> bool {
        #[cfg(test)]
        self.session_edited_runs
            .set(self.session_edited_runs.get() + 1);
        let Some(index) = self.session_named(&self.session_name) else {
            return true;
        };
        setup_key(&self.sessions[index]) != setup_key(&self.capture_session())
    }

    pub(crate) fn start_new_session(&mut self) {
        self.session_name = self.unused_session_name("");
        self.selected_session = None;
        self.cancel_confirm();
        self.touch_session();
        self.push_log("Started a new session.", LogTone::Muted);
    }

    /// Renames the saved entry and the current name.  `false` refuses a
    /// name another saved session already has, saved or not.
    pub(crate) fn rename_session(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            self.push_log("Give the session a name before renaming.", LogTone::Amber);
            return false;
        }
        let current = self.session_named(&self.session_name);
        if let Some(other) = self.session_named(name) {
            if current != Some(other) {
                self.push_log(
                    format!("A session named “{name}” is already saved. Pick another name."),
                    LogTone::Amber,
                );
                return false;
            }
        }
        if let Some(index) = current {
            self.sessions[index].name = name.to_owned();
        }
        self.session_name = name.to_owned();
        self.touch_session();
        true
    }

    pub(crate) fn save_session(&mut self) {
        let session = self.capture_session();
        if session.name.is_empty() {
            self.push_log("Give the session a name before saving.", LogTone::Amber);
            return;
        }
        self.cancel_confirm();
        if let Some(index) = self.session_named(&session.name) {
            let name = session.name.clone();
            self.sessions[index] = session;
            self.selected_session = Some(index);
            self.touch_session();
            self.push_log(format!("Updated session “{name}”."), LogTone::Teal);
            return;
        }
        let name = session.name.clone();
        self.sessions.insert(0, session);
        self.selected_session = Some(0);
        self.touch_session();
        self.push_log(format!("Saved session “{name}”."), LogTone::Teal);
    }

    /// Adds the setup under `name`.  `false` leaves the inline field open:
    /// a saved session of that name is never replaced here.
    pub(crate) fn save_session_as(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            self.push_log("Give the session a name before saving.", LogTone::Amber);
            return false;
        }
        if self.session_named(name).is_some() {
            self.push_log(
                format!("A session named “{name}” is already saved. Pick another name."),
                LogTone::Amber,
            );
            return false;
        }
        let mut session = self.capture_session();
        session.name = name.to_owned();
        self.cancel_confirm();
        self.sessions.insert(0, session);
        self.selected_session = Some(0);
        self.session_name = name.to_owned();
        self.touch_session();
        self.push_log(format!("Saved session “{name}”."), LogTone::Teal);
        true
    }

    pub(crate) fn session_named(&self, name: &str) -> Option<usize> {
        let name = name.trim();
        self.sessions
            .iter()
            .position(|session| session.name.trim().eq_ignore_ascii_case(name))
    }

    /// The first free name: `base` itself, then `"<base> N"`.  A base that
    /// already ends in `" N"` continues from `N + 1`, so repeated Save as
    /// does not stack suffixes.
    pub(crate) fn unused_session_name(&self, base: &str) -> String {
        let base = base.trim();
        let fallback = t!("common.untitled_session");
        let base = if base.is_empty() {
            fallback.as_ref()
        } else {
            base
        };
        let (root, mut number, continue_suffix) = match base.rsplit_once(' ') {
            Some((root, digits))
                if !root.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) =>
            {
                match digits
                    .parse::<usize>()
                    .ok()
                    .and_then(|number| number.checked_add(1))
                {
                    Some(next) => (root, next, true),
                    None => (base, 2, false),
                }
            }
            _ => (base, 2, false),
        };
        if !continue_suffix && self.session_named(base).is_none() {
            return base.to_owned();
        }
        loop {
            let name = format!("{root} {number}");
            if self.session_named(&name).is_none() {
                return name;
            }
            number = number.saturating_add(1);
        }
    }

    pub(crate) fn delete_session(&mut self, index: usize) {
        self.cancel_confirm();
        if index >= self.sessions.len() {
            return;
        }
        let removed = self.sessions.remove(index);
        self.selected_session = match self.selected_session {
            Some(current) if current == index => None,
            Some(current) if current > index => Some(current - 1),
            other => other,
        };
        self.touch_session();
        self.push_log(
            format!("Deleted session “{}”.", removed.name),
            LogTone::Muted,
        );
    }

    pub(crate) fn apply_session(&mut self, index: usize) {
        // An old session stores path 1 in its mix fields.  An EQ or gate it
        // never stored stays the current first path's.
        let first = self.path_slots()[0];
        let current = self.paths[first]
            .as_ref()
            .map(|path| {
                PathPref::from_mix(
                    path.name.clone(),
                    path.colour,
                    &path.mix,
                    path.nam_settings(),
                    &path.cab_file,
                    Vec::new(),
                )
            })
            .unwrap_or_default();
        let Some(stored) = self.sessions.get_mut(index) else {
            return;
        };
        stored.migrate_paths(&current);
        // The stored session keeps the safe values.
        sanitize_session(stored);
        let session = stored.clone();
        self.session_name = session.name.clone();
        self.sample_rate = session.rate;
        self.buffer_size = session.buffer;
        self.output_rate = session.output_rate;
        self.output_buffer = if session.output_buffer == 0 {
            session.buffer
        } else {
            session.output_buffer
        };
        self.input_gain = session.input_gain;
        self.output_gain = session.output_gain;
        self.input_channels = session.input_channels;
        self.mute = session.mute;
        self.drift = session.drift;
        // The Linux toggle was saved independently of the Windows mode.
        let legacy_mode = WasapiOutputMode::from_low_latency(session.low_latency_output);
        let mode = if cfg!(target_os = "windows") {
            session.wasapi_output_mode.unwrap_or(legacy_mode)
        } else {
            legacy_mode
        };
        self.set_wasapi_output_mode(mode);
        self.bridge_buffer_mode = bridge_buffer_from_pref(session.bridge_buffer_mode);
        self.bridge_buffer_ms = session.bridge_buffer_ms;
        self.match_paths_result = None;
        self.match_paths_ticks.clear();
        self.match_paths_status = None;
        // The click is not part of a session.  It stays with the physical
        // device, matched by id and backend.
        let current_output = self.selected_output();
        let live: Vec<(&str, &str, u8)> = std::iter::once((
            current_output.id.as_str(),
            current_output.backend.as_str(),
            self.clock_output.click_mask,
        ))
        .chain(self.extra_outputs.iter().map(|live| {
            (
                live.id.as_str(),
                live.backend.as_str(),
                live.settings.click_mask,
            )
        }))
        .collect();
        let live_mask = |id: &str, backend: &str| {
            live.iter()
                .find(|(live_id, live_backend, _)| {
                    *live_id == id && live_backend.eq_ignore_ascii_case(backend)
                })
                .map_or(0, |&(_, _, mask)| mask)
        };
        let session_output = restore_device(
            &self.devices.inventory.outputs,
            &session.output_id,
            &session.output_backend,
            &session.output,
        )
        .index()
        .and_then(|index| self.devices.inventory.outputs.get(index))
        .unwrap_or(current_output);
        let mut clock = session.clock_output;
        clock.click_mask = live_mask(&session_output.id, &session_output.backend);
        let extra_outputs: Vec<_> = session
            .extra_outputs
            .iter()
            .cloned()
            .map(|mut extra_output| {
                // A scan can re-enumerate an extra output.  Adopt its live id
                // and name before the click-mask lookup.
                restore_extra_output(&self.devices.inventory.outputs, &mut extra_output);
                extra_output.settings.click_mask =
                    live_mask(&extra_output.id, &extra_output.backend);
                extra_output
            })
            .collect();
        // Device maps are in the session's path order.  Install remaps
        // them onto the slots the paths land in.
        self.install_paths(&session.paths, clock, extra_outputs, 0);
        self.install_match_paths(session.match_paths);
        self.reset_output_trim_origins();
        self.apply_gains();
        self.engine
            .set_master(self.mute, self.input_channels, self.drift);
        // A session does not store File mode.
        self.set_input_source(crate::app::file_input::InputSource::Device);
        self.apply_bridge_buffer();
        self.selected_session = Some(index);
        self.cancel_confirm();
        let mut device_missing = false;
        let input_label = if session.input.is_empty() {
            session.input_id.as_str()
        } else {
            session.input.as_str()
        };
        match restore_input(
            &self.devices.inventory.asio,
            &self.devices.inventory.inputs,
            &session.input_id,
            &session.input_backend,
            &session.input,
        ) {
            Some(found) => {
                if let Some(device_index) = found.restore.index() {
                    match found.group {
                        InputGroup::LowLatency => {
                            self.devices.asio_idx = device_index;
                            self.devices.use_asio_input = true;
                            self.accept_asio_device();
                        }
                        InputGroup::System => {
                            self.devices.input_idx = device_index;
                            self.devices.use_asio_input = false;
                            self.accept_input_device();
                        }
                    }
                }
                if self.log_device_restore("Session input", input_label, found.restore) {
                    device_missing = true;
                }
            }
            None => {
                if self.log_device_restore("Session input", input_label, DeviceRestore::Missing) {
                    device_missing = true;
                }
            }
        }
        let output_label = if session.output.is_empty() {
            session.output_id.as_str()
        } else {
            session.output.as_str()
        };
        let output_restore = restore_device(
            &self.devices.inventory.outputs,
            &session.output_id,
            &session.output_backend,
            &session.output,
        );
        if let Some(output_index) = output_restore.index() {
            self.devices.output_idx = output_index;
            self.accept_output_device();
        }
        if self.log_device_restore("Session output", output_label, output_restore) {
            device_missing = true;
        }
        // A saved device that is not connected is an error.  The mix above
        // was still applied; do not report the session as loaded.
        if !device_missing {
            self.push_log(format!("Loaded session “{}”.", session.name), LogTone::Blue);
        }
        self.touch_session();
    }

    /// An empty label is nothing stored, not a miss.
    fn log_device_restore(&mut self, role: &str, label: &str, restore: DeviceRestore) -> bool {
        let Some(note) = device_restore_note(role, label, restore) else {
            return false;
        };
        let missing = matches!(restore, DeviceRestore::Missing);
        self.push_log(
            note,
            if missing {
                LogTone::Red
            } else {
                LogTone::Amber
            },
        );
        missing
    }
}

#[cfg(test)]
mod tests;
