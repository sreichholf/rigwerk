use super::{
    chain_root, clearable_stale, dead_owners, decide_quantum_force, default_pcm_is_pipewire,
    is_pipewire_pcm, metadata_value, owned_restore, owner_is_live, parse_force_markers,
    parse_state, stale_restore, ForceMarker, ForceOwner, QuantumForce,
};

fn owner(pid: u32, start: u64) -> ForceOwner {
    ForceOwner { pid, start }
}

fn marker(pid: u32, start: u64, previous: u32, forced: u32) -> ForceMarker {
    ForceMarker {
        owner: owner(pid, start),
        previous,
        forced,
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_pipewire_pcm_is_recognised_with_or_without_a_host_prefix() {
    assert!(is_pipewire_pcm("ALSA:pipewire"));
    assert!(is_pipewire_pcm("alsa:pipewire"));
    assert!(is_pipewire_pcm("pipewire"));
    assert!(!is_pipewire_pcm("ALSA:default"));
    assert!(!is_pipewire_pcm("ALSA:pulse"));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_forced_quantum_wins_over_the_default() {
    let text = "update: id:0 key:'clock.quantum' value:'1024' type:''\n\
                update: id:0 key:'clock.force-quantum' value:'64' type:''\n\
                update: id:0 key:'clock.rate' value:'48000' type:''";
    let state = parse_state(text);
    assert_eq!(state.quantum, 64);
    assert_eq!(state.rate, 48_000);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn zero_force_falls_back_to_the_default_quantum() {
    let text = "update: id:0 key:'clock.quantum' value:'1024' type:''\n\
                update: id:0 key:'clock.force-quantum' value:'0' type:''";
    assert_eq!(parse_state(text).quantum, 1024);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn values_are_read_from_the_metadata_line() {
    let text = "update: id:0 key:'clock.rate' value:'44100' type:''";
    assert_eq!(metadata_value(text, "clock.rate"), Some(44_100));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_pulse_default_is_not_pipewire_just_because_the_name_default_appears() {
    let pulse = "pcm.!default {\n    type pulse\n    hint { show on description \"Default\" }\n}\n";
    assert!(!default_pcm_is_pipewire(pulse));
    let pipewire = "pcm.!default {\n    type pipewire\n}\n";
    assert!(default_pcm_is_pipewire(pipewire));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_later_default_block_overrides_an_earlier_one() {
    let config = "pcm.!default { type pipewire }\n\
                  pcm.!default { type pulse }\n";
    assert!(!default_pcm_is_pipewire(config));
    let back = "pcm.!default { type pulse }\n\
                pcm.!default { type pipewire }\n";
    assert!(default_pcm_is_pipewire(back));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_commented_pipewire_type_does_not_count() {
    let config = "pcm.!default {\n    # type pipewire\n    type pulse\n}\n";
    assert!(!default_pcm_is_pipewire(config));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_unread_quantum_is_not_treated_as_zero_and_a_write_is_owned() {
    assert_eq!(
        decide_quantum_force(None, false, false, false),
        QuantumForce::Untouched
    );
    assert_eq!(
        decide_quantum_force(Some(0), false, false, false),
        QuantumForce::Untouched
    );
    assert_eq!(
        decide_quantum_force(Some(0), true, true, false),
        QuantumForce::Owned { previous: 0 }
    );
    assert_eq!(
        decide_quantum_force(Some(1024), true, false, true),
        QuantumForce::RolledBack
    );
    assert_eq!(
        decide_quantum_force(Some(1024), true, false, false),
        QuantumForce::Owned { previous: 1024 }
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn restore_quantum_reports_a_missing_tool() {
    match super::restore_quantum(0) {
        Ok(()) => {}
        Err(error) => assert!(
            error.contains("pw-metadata"),
            "restore error should name the tool: {error}"
        ),
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_marker_records_its_owner_and_both_values() {
    let text = "update: id:0 key:'rigwerk.force.4242.77.previous' value:'1024' type:''\n\
                update: id:0 key:'rigwerk.force.4242.77.forced' value:'64' type:''";
    assert_eq!(parse_force_markers(text), vec![marker(4242, 77, 1024, 64)]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_live_owner_needs_an_unchanged_start_time() {
    assert!(owner_is_live(7, Ok(7)), "the same process start time");
    assert!(
        !owner_is_live(7, Ok(8)),
        "a different start time means the PID was reused"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_unreadable_process_is_not_called_dead() {
    use std::io::ErrorKind;
    assert!(
        !owner_is_live(7, Err(ErrorKind::NotFound)),
        "a missing process is dead"
    );
    assert!(
        owner_is_live(7, Err(ErrorKind::PermissionDenied)),
        "a read that failed for another reason cannot prove it dead"
    );
    assert!(
        owner_is_live(0, Err(ErrorKind::NotFound)),
        "a marker written without /proc stays live"
    );
    assert!(
        owner_is_live(0, Ok(99)),
        "a missing start time stays live whatever was read"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn two_live_owners_never_restore_each_other() {
    let a = marker(11, 100, 0, 64);
    let b = marker(22, 200, 0, 64);
    let local = owner(33, 300);
    let live = |pid, start| (pid == 11 && start == 100) || (pid == 22 && start == 200);
    assert_eq!(
        stale_restore(&[a, b], 64, local, live),
        None,
        "two live writers claim the same value"
    );
    assert_eq!(
        owned_restore(&[a, b], a.owner, 64, live),
        None,
        "b is still running"
    );
    assert_eq!(
        owned_restore(&[a, b], b.owner, 64, live),
        None,
        "a is still running"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn quantum_updates_share_a_lock_until_the_owner_finishes() {
    let runtime_dir =
        std::env::temp_dir().join(format!("rigwerk-quantum-lock-{}", std::process::id()));
    std::fs::create_dir(&runtime_dir).unwrap();
    let first = super::open_quantum_lock(&runtime_dir).unwrap();
    let second = super::open_quantum_lock(&runtime_dir).unwrap();
    first.lock().unwrap();
    let blocked = second.try_lock();
    drop(first);
    let acquired = second.try_lock();
    drop(second);
    std::fs::remove_dir_all(&runtime_dir).unwrap();
    assert!(matches!(blocked, Err(std::fs::TryLockError::WouldBlock)));
    assert!(acquired.is_ok());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_dead_owner_is_restored() {
    let dead = marker(42, 1, 0, 64);
    assert_eq!(
        stale_restore(&[dead], 64, owner(7, 7), |_, _| false),
        Some(0)
    );
    assert_eq!(
        stale_restore(
            &[marker(42, 1, 0, 64), marker(43, 2, 0, 64)],
            64,
            owner(7, 7),
            |_, _| false
        ),
        Some(0),
        "two dead writers that agree on the previous value"
    );
    assert_eq!(
        stale_restore(
            &[marker(42, 1, 0, 64), marker(43, 2, 1024, 64)],
            64,
            owner(7, 7),
            |_, _| false
        ),
        None,
        "disagreeing previous values are ambiguous"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_value_another_app_changed_is_not_restored() {
    let dead = marker(42, 1, 0, 64);
    assert_eq!(stale_restore(&[dead], 128, owner(7, 7), |_, _| false), None);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_global_marker_from_an_older_build_is_ignored() {
    let text = "update: id:0 key:'rigwerk.previous-quantum' value:'0' type:''\n\
                update: id:0 key:'rigwerk.forced-quantum' value:'64' type:''\n\
                update: id:0 key:'clock.force-quantum' value:'64' type:''";
    assert!(parse_force_markers(text).is_empty());
    assert_eq!(
        stale_restore(&parse_force_markers(text), 64, owner(7, 7), |_, _| false),
        None
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn absent_and_malformed_markers_are_ignored() {
    assert!(parse_force_markers("").is_empty());
    let text = "update: id:0 key:'rigwerk.force.12.34.previous' value:'0' type:''\n\
                update: id:0 key:'rigwerk.force.12.34.forced' value:'none' type:''\n\
                update: id:0 key:'rigwerk.force.bad.34.previous' value:'0' type:''\n\
                update: id:0 key:'rigwerk.force.12.34.extra.previous' value:'0' type:''\n\
                update: id:0 key:'rigwerk.force.12.34.forced' value:'64' type:''\n\
                update: id:0 key:'clock.quantum' value:'1024' type:''";
    assert_eq!(parse_force_markers(text), vec![marker(12, 34, 0, 64)]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_clean_stop_restores_only_its_own_force() {
    let mine = marker(7, 70, 0, 64);
    let alone = |_, _| false;
    assert_eq!(
        owned_restore(&[mine], mine.owner, 64, alone),
        Some(0),
        "the value this instance forced"
    );
    assert_eq!(
        owned_restore(&[mine], mine.owner, 128, alone),
        None,
        "another app changed the value"
    );
    assert_eq!(
        owned_restore(&[mine], mine.owner, 0, alone),
        None,
        "the force is already gone"
    );
    assert_eq!(
        owned_restore(&[mine], owner(8, 80), 64, alone),
        None,
        "a different instance has no marker to undo"
    );
    assert_eq!(
        owned_restore(&[marker(7, 70, 0, 0)], mine.owner, 0, alone),
        None,
        "a marker with no forced value restores nothing"
    );
    assert_eq!(
        owned_restore(&[mine, marker(8, 80, 1024, 64)], mine.owner, 64, alone),
        None,
        "another record of the same value names a different previous"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_second_force_records_the_first_previous_value() {
    let a = marker(1, 10, 0, 64);
    assert_eq!(chain_root(&[a], 64), 0);
    assert_eq!(
        chain_root(&[a, marker(2, 20, 0, 64)], 64),
        0,
        "two writers agree on the root"
    );
    assert_eq!(
        chain_root(&[a, marker(2, 20, 1024, 64)], 64),
        64,
        "two writers disagree, so the current force is kept"
    );
    assert_eq!(chain_root(&[a], 128), 128, "not a RigWerk force");
    assert_eq!(chain_root(&[a], 0), 0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn only_dead_markers_that_no_longer_match_are_cleared() {
    let a = marker(11, 100, 0, 64);
    let b = marker(22, 200, 0, 128);
    let own = owner(33, 300);
    let live = |pid, _: u64| pid == 11;
    assert_eq!(
        clearable_stale(&[a, b], 64, own, live),
        vec![b.owner],
        "a is live and b no longer matches"
    );
    assert_eq!(
        dead_owners(&[a, b], own, live),
        vec![b.owner],
        "recovery clears every dead marker after a restore"
    );
}
