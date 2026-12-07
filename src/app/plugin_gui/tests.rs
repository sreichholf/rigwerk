use super::*;

#[test]
fn floating_clap_window_consumes_visibility_requests() {
    use rigwerk_audio::clap::tests::{
        fake_gui_for_test, gui_events, request_gui_visibility_for_test,
    };

    let _main = rigwerk_audio::claim_main_thread();
    let plugin = fake_gui_for_test(true);
    let handle = plugin.handle().clone();
    let mut window = ClapGuiWindow::open(handle.clone(), "Fake", 1.0).expect("open");
    assert!(request_gui_visibility_for_test(&handle, false));
    assert!(!window.service(1.0));
    assert_eq!(gui_events().last(), Some(&"gui.hide"));
    assert_eq!(window.host.take_gui_visibility(), None, "request consumed");
    assert!(request_gui_visibility_for_test(&handle, true));
    assert!(!window.service(1.0));
    assert_eq!(gui_events().last(), Some(&"gui.show"));
    assert_eq!(window.host.take_gui_visibility(), None);
    let calls = gui_events();
    assert!(!window.service(1.0));
    assert_eq!(gui_events(), calls, "requests delivered once");
}

#[cfg(target_os = "windows")]
#[test]
fn embedded_clap_window_applies_visibility_and_its_format_title() {
    use rigwerk_audio::clap::tests::{
        fake_gui_for_test, gui_events, request_gui_visibility_for_test,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

    let _main = rigwerk_audio::claim_main_thread();
    let plugin = fake_gui_for_test(false);
    let handle = plugin.handle().clone();
    let mut window = ClapGuiWindow::open(handle.clone(), "Fake", 1.0).expect("open");
    let frame = window.frame.as_ref().expect("embedded frame");
    assert_eq!(native_title(&**frame), "Fake - CLAP");
    let ParentWindow::Win32(hwnd) = frame.parent();
    for show in [false, true] {
        assert!(request_gui_visibility_for_test(&handle, show));
        assert!(!window.service(1.0));
        assert_eq!(unsafe { IsWindowVisible(HWND(hwnd)).as_bool() }, show);
        assert_eq!(
            gui_events().last(),
            Some(&if show { "gui.show" } else { "gui.hide" })
        );
        assert_eq!(window.host.take_gui_visibility(), None);
    }
}

#[test]
fn clap_window_acknowledges_a_destroyed_close_without_hiding_again() {
    use rigwerk_audio::clap::tests::{close_gui_for_test, fake_gui_for_test, gui_events};

    let _main = rigwerk_audio::claim_main_thread();
    for destroyed in [false, true] {
        let plugin = fake_gui_for_test(true);
        let handle = plugin.handle().clone();
        let mut window = ClapGuiWindow::open(handle.clone(), "Fake", 1.0).expect("open");
        close_gui_for_test(&handle, destroyed);
        assert!(window.service(1.0));
        let before = gui_events().len();
        drop(window);
        let events = gui_events();
        let expected = if destroyed {
            vec!["gui.destroy"]
        } else {
            vec!["gui.hide", "gui.destroy"]
        };
        assert_eq!(&events[before..], expected);
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn native_title(frame: &dyn EditorFrame) -> String {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;

        let ParentWindow::Win32(hwnd) = frame.parent();
        let mut text = [0u16; 512];
        let length = unsafe { GetWindowTextW(HWND(hwnd), &mut text) };
        String::from_utf16_lossy(&text[..length as usize])
    }
    #[cfg(target_os = "linux")]
    {
        use xcb::{x, XidNew};

        let ParentWindow::X11(window) = frame.parent();
        let (connection, _) = xcb::Connection::connect(None).expect("reach the X server");
        let request = connection.send_request(&x::GetProperty {
            delete: false,
            window: x::Window::new(window as u32),
            property: x::ATOM_WM_NAME,
            r#type: x::ATOM_STRING,
            long_offset: 0,
            long_length: 128,
        });
        let reply = connection
            .wait_for_reply(request)
            .expect("read window title");
        String::from_utf8(reply.value::<u8>().to_vec()).expect("UTF-8 title")
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn opens_and_closes_a_clap_window() {
    use std::path::PathBuf;

    let Ok(path) = std::env::var("RIGWERK_CLAP_FIXTURE") else {
        return;
    };
    let _main = rigwerk_audio::claim_main_thread();
    let path = PathBuf::from(path);
    let candidates = rigwerk_audio::clap::scan_bundle(&path).expect("scan the fixture");
    let candidate = candidates.first().expect("the fixture exposes a plugin");
    let app = crate::app::blank_app();
    let pref = rigwerk_audio::PluginPref {
        path: path.display().to_string(),
        format: rigwerk_audio::PluginFormat::Clap,
        class_id: Some(candidate.plugin_id.clone()),
        name: candidate.name.clone(),
        ..rigwerk_audio::PluginPref::default()
    };
    app.engine
        .add_plugin(app.selected_path, pref)
        .expect("load the fixture");
    let Some(handle) = app.engine.plugin_handle(app.selected_path, 0) else {
        panic!("the fixture did not load");
    };
    assert!(handle.has_editor(), "the fixture exposes an editor");
    let mut window =
        ClapGuiWindow::open(handle, &candidate.name, 1.0).expect("open the fixture window");
    if let Some(frame) = &window.frame {
        assert_eq!(native_title(&**frame), format!("{} - CLAP", candidate.name));
    }
    assert!(!window.service(1.0));
    drop(window);
}

/// Opens AGain's VSTGUI editor the way the Plugins page does, runs a few
/// frames (the engine's service, which drives the run loop, and the
/// window's poll) and closes it.  SDK 3.8 VSTGUI takes its run loop from
/// the factory's host context, which offers one.  On Linux the editor's
/// run-loop entries are gone once the plugin is.  Needs
/// `RIGWERK_VST3_FIXTURES` (see `scripts/vst3-fixtures.sh`) and, on Linux,
/// an X server: CI runs it under `xvfb-run`.
#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn vst3_fixture_opens_and_closes_a_vst3_window() {
    let Some(bundle) = rigwerk_audio::vst3_fixture("again") else {
        return;
    };
    #[cfg(target_os = "linux")]
    assert!(
        std::env::var_os("DISPLAY").is_some(),
        "RIGWERK_VST3_FIXTURES is set but there is no X server; run under xvfb-run"
    );
    let _main = rigwerk_audio::claim_main_thread();
    // Xvfb resets itself when its last client disconnects, and refuses
    // connections while it does: between the old editor window closing and
    // the reopened one connecting there would be none.  A desktop X server
    // never resets, so the test keeps a client of its own.
    #[cfg(target_os = "linux")]
    let _x_client = xcb::Connection::connect(None).expect("reach the X server");
    let mut app = crate::app::blank_app();
    assert!(app.add_plugin_from_bundle(&bundle, Some("AGain VST3")));
    let key = EffectKey {
        path: app.selected_path,
        effect: 0,
    };
    let views = app.engine.plugin_views(key.path);
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].error, None);
    assert!(views[0].has_editor, "AGain has a VSTGUI editor");
    assert!(app.open_plugin_gui(key), "the editor did not open");
    let GuiKind::Vst3 { window } = &app.plugin_gui.as_ref().unwrap().kind else {
        panic!("a VST3 editor");
    };
    let title = native_title(&*window.frame);
    assert!(title.ends_with(" - VST3"), "VST3 window title: {title}");
    for _ in 0..10 {
        app.engine.service_plugins();
        app.poll_plugin_gui();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.plugin_gui.is_some(), "the editor closed on its own");
    #[cfg(target_os = "linux")]
    let (fds, timers) = rigwerk_audio::vst3::run_loop_counts();
    #[cfg(target_os = "linux")]
    assert!(
        fds + timers > 0,
        "VSTGUI registered nothing with the run loop"
    );
    // AGain asks to be reloaded (as `kReloadComponent` does): the effect
    // is rebuilt, and its editor opens again on the new instance.
    let old = app
        .engine
        .plugin_handle(key.path, key.effect)
        .expect("loaded");
    old.request_restart_for_test(rigwerk_audio::vst3::RELOAD_COMPONENT);
    let old_id = old.instance_id();
    drop(old);
    for _ in 0..5 {
        app.engine.service_plugins();
        app.poll_plugin_gui();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let new = app
        .engine
        .plugin_handle(key.path, key.effect)
        .expect("reloaded");
    assert_ne!(new.instance_id(), old_id, "the effect was rebuilt");
    assert_eq!(app.engine.plugin_views(key.path)[0].error, None);
    let log: Vec<String> = app.log.iter().map(|entry| entry.text.clone()).collect();
    let gui = app
        .plugin_gui
        .as_ref()
        .unwrap_or_else(|| panic!("the editor opened again: {log:?}"));
    assert_eq!(gui.instance_id(), new.instance_id());
    drop(new);
    app.finish_plugin_gui();
    assert!(app.plugin_gui.is_none());
    // Removing the effect unloads AGain: none of its handlers is left for
    // the run loop to call.
    app.engine.remove_plugin(key.path, key.effect);
    app.engine.service_plugins();
    #[cfg(target_os = "linux")]
    assert_eq!(rigwerk_audio::vst3::run_loop_counts(), (0, 0));
}

/// A saved effect that was never opened (the bridge has not started) opens
/// its editor through `open_plugin_editor`, which loads it first.  Needs
/// `RIGWERK_VST3_FIXTURES` like the test above.
#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn opening_a_saved_effect_editor_loads_it_first() {
    let Some(bundle) = rigwerk_audio::vst3_fixture("again") else {
        return;
    };
    #[cfg(target_os = "linux")]
    assert!(
        std::env::var_os("DISPLAY").is_some(),
        "RIGWERK_VST3_FIXTURES is set but there is no X server; run under xvfb-run"
    );
    let _main = rigwerk_audio::claim_main_thread();
    #[cfg(target_os = "linux")]
    let _x_client = xcb::Connection::connect(None).expect("reach the X server");
    let mut app = crate::app::blank_app();
    assert!(app.add_plugin_from_bundle(&bundle, Some("AGain VST3")));
    let prefs = app.engine.plugin_prefs(app.selected_path);
    app.engine.restore_plugins(app.selected_path, prefs);
    let views = app.engine.plugin_views(app.selected_path);
    assert_eq!(views.len(), 1);
    assert!(!views[0].loaded(), "the saved effect starts unopened");
    assert!(!views[0].has_editor, "its editor is unknown until it loads");

    app.open_plugin_editor(0);

    assert!(app.engine.plugin_views(app.selected_path)[0].loaded());
    assert!(app.plugin_gui.is_some(), "the editor did not open");
    app.finish_plugin_gui();
}

#[test]
fn poll_with_no_editor_leaves_the_window_unset() {
    let mut app = crate::app::blank_app();
    app.poll_plugin_gui();
    assert!(app.plugin_gui.is_none());
}
