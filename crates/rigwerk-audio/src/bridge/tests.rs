use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::{select, Backend, Shared, StartConfig};

pub fn plain() -> StartConfig {
    StartConfig {
        asio_clsid: None,
        input_id: Some("wasapi:input".into()),
        output_id: "wasapi:output".into(),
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
    }
}

/// Output settings do not change the arm.  Every target selects every arm.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn system_devices_fall_back_to_cpal() {
    let mut config = plain();
    config.output_rate = Some(44_100);
    config.low_latency_request = true;
    config.exclusive_output = true;
    assert_eq!(select(&config), Backend::Cpal);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_output_asio_driver_picks_the_output_bridge() {
    let mut config = plain();
    config.output_asio_clsid = Some(1);
    assert_eq!(select(&config), Backend::AsioOutput(1));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_input_asio_driver_picks_the_input_bridge() {
    let mut config = plain();
    config.asio_clsid = Some(2);
    // The output id does not matter: ASIO input owns the clock.
    config.output_id = "pipewire:test_sink".into();
    assert_eq!(select(&config), Backend::AsioInput(2));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_input_asio_driver_outranks_a_native_input() {
    let mut config = plain();
    config.asio_clsid = Some(5);
    config.input_id = Some("pipewire:test_source".into());
    assert_eq!(select(&config), Backend::AsioInput(5));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_output_asio_driver_outranks_a_native_input() {
    let mut config = plain();
    config.output_asio_clsid = Some(4);
    config.input_id = Some("pipewire:test_sink".into());
    assert_eq!(select(&config), Backend::AsioOutput(4));
}

/// Equal clsids still select the output arm.  That path turns them into
/// a duplex run.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_output_asio_driver_outranks_an_input_one() {
    let mut config = plain();
    config.output_asio_clsid = Some(3);
    config.asio_clsid = Some(3);
    assert_eq!(select(&config), Backend::AsioOutput(3));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_native_input_id_picks_the_native_client() {
    let mut config = plain();
    config.input_id = Some("pipewire:test_sink".into());
    assert_eq!(select(&config), Backend::LinuxNative);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_native_output_id_picks_the_native_client() {
    let mut config = plain();
    config.output_id = "pipewire:test_source".into();
    assert_eq!(select(&config), Backend::LinuxNative);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_alsa_pipewire_shim_is_not_native() {
    let mut config = plain();
    config.output_id = "pipewire".into();
    config.input_id = Some("alsa:pipewire".into());
    assert_eq!(select(&config), Backend::Cpal);
}

/// A node named `pipewire` is the bare plugin id, not a node.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_pipewire_prefix_without_a_node_is_not_native() {
    let mut config = plain();
    config.output_id = "pipewire:".into();
    assert_eq!(select(&config), Backend::Cpal);

    config.output_id = "pipewire:pipewire".into();
    assert_eq!(select(&config), Backend::Cpal);
}

/// A silent fallback would bridge on the wrong host.
#[cfg(not(target_os = "windows"))]
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_asio_arms_are_not_here() {
    let shared = Arc::new(Shared::new(48_000));
    let stop = Arc::new(AtomicBool::new(false));
    for backend in [Backend::AsioOutput(1), Backend::AsioInput(2)] {
        let error = backend
            .run(&plain(), Arc::clone(&shared), Arc::clone(&stop))
            .unwrap_err();
        assert!(error.contains("not available on this platform"), "{error}");
    }
}

#[cfg(not(target_os = "linux"))]
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_native_arm_is_not_here() {
    let shared = Arc::new(Shared::new(48_000));
    let stop = Arc::new(AtomicBool::new(false));
    let error = Backend::LinuxNative
        .run(&plain(), shared, stop)
        .unwrap_err();
    assert!(error.contains("not available on this platform"), "{error}");
}
