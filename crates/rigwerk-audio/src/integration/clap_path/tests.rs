use clap_sys::ext::audio_ports::CLAP_AUDIO_PORT_IS_MAIN;
use rigwerk_plugins::clap::tests::fake;
use rigwerk_plugins::plugins::PluginPref;
use rigwerk_plugins::{set_test_loader, PluginFormat, TEST_PATH};

use crate::path::PathControls;

const MAIN: u32 = CLAP_AUDIO_PORT_IS_MAIN;

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn clap_requested_bypass_processing_keeps_dry_audio_without_heap_calls() {
    use crate::rt_guard::RtGuard;
    use rigwerk_plugins::plugins::ChainRuntime;

    let _main = crate::claim_main_thread();
    for flagged in [false, true] {
        for mode in 0..3 {
            fake::reset(fake::Fail::Nothing);
            fake::offer_params(true);
            fake::declare_ports(&[(2, MAIN), (2, 0)], &[(2, MAIN)]);
            if flagged {
                fake::first_parameter(
                    7,
                    0.0,
                    2.0,
                    1.0,
                    clap_sys::ext::params::CLAP_PARAM_REQUIRES_PROCESS,
                );
            }
            let plugin = fake::load_restoring("fake", &PluginPref::default()).expect("load");
            let handle = plugin.handle().clone();
            fake::record_audio(false);
            let mut chain = ChainRuntime::for_test(48_000);
            chain.insert_clap_for_test(plugin);
            match mode {
                0 => chain.set_bypass(0, true),
                1 => chain.set_mix(0, 0.0),
                _ => chain.set_chain_bypass(true),
            }
            handle.set_parameter(7, 0.25).expect("gain");
            fake::request_process();
            fake::request_process();
            let (mut left, mut right) = ([0.25; 32], [-0.5; 32]);
            let guard = RtGuard::enter();
            let failed = chain.process(&mut left, &mut right, 32);
            let counts = (guard.allocations(), guard.frees());
            drop(guard);
            assert!(!failed);
            assert_eq!(counts, (0, 0), "flagged={flagged}, bypass mode={mode}");
            assert_eq!(left, [0.25; 32]);
            assert_eq!(right, [-0.5; 32]);
            assert_eq!(fake::process_calls(), 1);
            handle.sync_full().expect("delivered");
            assert_eq!(handle.parameters()[0].value, 0.25);
            chain.process(&mut left, &mut right, 32);
            assert_eq!(fake::process_calls(), 1, "requests coalesce");
        }
    }
}

/// The path rebuilds a fake whose controls changed: the new instance has
/// the new ids, keeps the values set before, and the new control is
/// settable.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn changed_controls_reload_the_plugin_with_its_new_controls() {
    let _main = crate::claim_main_thread();
    fake::reset(fake::Fail::Nothing);
    fake::offer_params(true);
    fake::declare_ports(&[(2, MAIN)], &[(2, MAIN)]);
    let loads = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = std::rc::Rc::clone(&loads);
    let _loader = set_test_loader(move |pref, _rate| {
        counted.set(counted.get() + 1);
        let plugin = fake::load_restoring("fake", pref)?;
        Ok((plugin, false))
    });
    let path = PathControls::new(48_000);
    path.add_plugin(PluginPref {
        path: format!("{TEST_PATH}clap"),
        format: PluginFormat::Clap,
        name: "Fake".to_owned(),
        ..PluginPref::default()
    })
    .expect("load the fake");
    path.set_plugin_parameter(0, 7, 0.25).expect("set the gain");
    let old = path.plugin_handle(0).expect("loaded");
    fake::rescan_params(true);
    path.service_plugins();
    assert_eq!(loads.get(), 2, "reloaded once");
    let new = path.plugin_handle(0).expect("reloaded");
    assert_ne!(new.instance_id(), old.instance_id());
    let view = path.plugin_views()[0].clone();
    assert_eq!(view.error, None);
    let ids: Vec<u32> = view.parameters.iter().map(|view| view.id).collect();
    assert_eq!(ids, [7, 11]);
    assert!(
        (view.parameters[0].value - 0.25).abs() < 1e-9,
        "the value came over"
    );
    path.set_plugin_parameter(0, 11, 1.0)
        .expect("the new control");
    path.service_plugins();
    assert_eq!(loads.get(), 2, "no second reload");
    drop(old);
}
