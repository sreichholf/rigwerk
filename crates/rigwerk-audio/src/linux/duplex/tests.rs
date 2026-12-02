use super::duplex_frames;
use super::virtual_source::{VirtualOutputSlot, VirtualWrite};

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_abandoned_virtual_write_publishes_silence_with_an_even_generation() {
    let slot = VirtualOutputSlot::new();
    {
        let write = VirtualWrite::begin(&slot);
        slot.write_frame(0, 1.0, 1.0);
        assert_eq!(slot.generation() % 2, 1, "the write is in flight");
        drop(write);
    }

    assert_eq!(slot.generation() % 2, 0);
    let mut left = [9.0; 4];
    let mut right = [9.0; 4];
    assert_eq!(slot.read(&mut left, &mut right, 4), 0);
    assert_eq!(left, [9.0; 4], "nothing was published");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_finished_virtual_write_publishes_its_frames() {
    let slot = VirtualOutputSlot::new();
    {
        let write = VirtualWrite::begin(&slot);
        slot.write_frame(0, 0.5, -0.5);
        write.finish(1);
    }

    assert_eq!(slot.generation() % 2, 0);
    let mut left = [0.0; 4];
    let mut right = [0.0; 4];
    assert_eq!(slot.read(&mut left, &mut right, 4), 1);
    assert_eq!((left[0], right[0]), (0.5, -0.5));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_abandoned_write_does_not_replay_the_previous_buffer() {
    let slot = VirtualOutputSlot::new();
    {
        let write = VirtualWrite::begin(&slot);
        slot.write_frame(0, 0.5, -0.5);
        write.finish(1);
    }
    {
        let _write = VirtualWrite::begin(&slot);
        slot.write_frame(0, 1.0, 1.0);
    }

    let mut left = [0.0; 4];
    let mut right = [0.0; 4];
    assert_eq!(slot.read(&mut left, &mut right, 4), 0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_empty_publication_clears_the_last_buffer() {
    let slot = VirtualOutputSlot::new();
    {
        let write = VirtualWrite::begin(&slot);
        slot.write_frame(0, 0.5, -0.5);
        write.finish(1);
    }

    slot.publish_empty();

    assert_eq!(slot.generation() % 2, 0);
    let mut left = [0.0; 4];
    let mut right = [0.0; 4];
    assert_eq!(slot.read(&mut left, &mut right, 4), 0);
}

/// Needs `RIGWERK_PW_SOURCE` and `RIGWERK_PW_SINK` (node names) and
/// `--ignored`.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
#[ignore = "needs a running PipeWire daemon and test nodes"]
pub fn duplex_bridge_runs_against_a_live_daemon() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let (Ok(source), Ok(sink)) = (
        std::env::var("RIGWERK_PW_SOURCE"),
        std::env::var("RIGWERK_PW_SINK"),
    ) else {
        panic!("set RIGWERK_PW_SOURCE and RIGWERK_PW_SINK");
    };
    let shared = Arc::new(crate::shared::Shared::new(48_000));
    shared.reset();
    let stop = Arc::new(AtomicBool::new(false));
    let config = crate::types::StartConfig {
        asio_clsid: None,
        input_id: Some(format!("pipewire:{source}")),
        output_id: format!("pipewire:{sink}"),
        output_asio_clsid: None,
        sample_rate: 48_000,
        buffer_size: 128,
        output_rate: None,
        output_buffer: 128,
        #[cfg(target_os = "windows")]
        asio_wrapper: false,
        low_latency_request: false,
        exclusive_output: false,
        #[cfg(target_os = "linux")]
        pipewire_low_latency: false,
        #[cfg(target_os = "linux")]
        dsp_active: false,
    };
    let thread = {
        let shared = Arc::clone(&shared);
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || crate::linux::native::run(&config, shared, stop))
    };
    let seconds: u64 = std::env::var("RIGWERK_PW_SECONDS")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(3);
    let mut peak_in = 0.0f32;
    let mut peak_out = 0.0f32;
    for _ in 0..seconds * 10 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let snapshot = shared.snapshot();
        peak_in = peak_in.max(snapshot.in_l);
        peak_out = peak_out.max(snapshot.out_l);
    }
    let snapshot = shared.snapshot();
    stop.store(true, Ordering::Relaxed);
    let result = thread.join().expect("bridge thread");
    eprintln!(
        "status={:?} mode={:?} error={:?} frames={} input_frames={} rate={} step={} \
         peak_in={peak_in} peak_out={peak_out} direct={} dropouts={} path_delay={:?}",
        snapshot.status,
        snapshot.output_mode,
        snapshot.error,
        snapshot.frames,
        snapshot.input_frames,
        snapshot.output_rate,
        snapshot.output_step_frames,
        snapshot.direct,
        snapshot.dropouts,
        snapshot.path_delay_ms,
    );
    assert!(result.is_ok(), "{result:?}");
    assert!(snapshot.direct, "the duplex node should be used");
    assert!(snapshot.frames > 0, "the node should have processed blocks");
    assert!(snapshot.input_frames > 0, "the source should be linked");
    assert!(peak_in > 0.0 && peak_out > 0.0, "audio should flow through");
    assert_eq!(snapshot.dropouts, 0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_duplex_node_asks_the_clock_buffer_not_the_larger_input_one() {
    // 256 frames on the output, a 1024-frame input buffer: the clock side
    // sets the quantum.
    assert_eq!(duplex_frames(false, 256, 48_000, false), 256);
    // Low latency ignores the raised output buffer until effects need room.
    assert_eq!(duplex_frames(true, 1024, 48_000, false), 64);
    assert_eq!(duplex_frames(true, 64, 48_000, true), 128);
    assert_eq!(duplex_frames(true, 64, 96_000, true), 256);
}
