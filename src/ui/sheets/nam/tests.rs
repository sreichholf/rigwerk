use eframe::egui;
use eframe::App as _;
use egui::{pos2, Event, Modifiers, Pos2};

use crate::app::nam::{
    nam_scan_count_for_test, reset_nam_scan_count_for_test, set_ctrl_v_for_test,
};
use crate::app::screen::Sheet;
use crate::app::{blank_app, RigWerkApp};
use crate::ui::theme;
use crate::ui::widgets::{node_named, run_frame, test_input};

fn styled() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    theme::configure_style(&ctx);
    ctx
}

fn frame(
    ctx: &egui::Context,
    app: &mut RigWerkApp,
    events: Vec<Event>,
) -> egui::accesskit::TreeUpdate {
    let mut input = test_input(None);
    input.events = events;
    run_frame(ctx, input, |ui| app.nam_sheet(ui, 0, 0))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn app_frame(
    ctx: &egui::Context,
    app: &mut RigWerkApp,
    events: Vec<Event>,
) -> egui::accesskit::TreeUpdate {
    let mut input = test_input(None);
    input.events = events;
    let mut frame = eframe::Frame::_new_kittest();
    run_frame(ctx, input, |ui| app.ui(ui, &mut frame))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn bounds(tree: &egui::accesskit::TreeUpdate, name: &str) -> egui::accesskit::Rect {
    node_named(tree, name).bounds().expect("bounds")
}

#[test]
fn the_nam_block_names_its_loudness_and_normalize_switch() {
    let ctx = styled();
    let mut app = blank_app();
    let _ = app.add_nam_block(0).expect("a block");
    let tree = frame(&ctx, &mut app, Vec::new());
    let normalize = node_named(&tree, "Normalize");
    assert_eq!(normalize.role(), egui::accesskit::Role::CheckBox);
    assert!(normalize.is_disabled());
    assert_eq!(
        normalize.description(),
        Some("This capture has no loudness figure; nothing to normalize.")
    );
}

fn text_field(tree: &egui::accesskit::TreeUpdate) -> &egui::accesskit::Node {
    tree.nodes
        .iter()
        .find(|(_, node)| node.role() == egui::accesskit::Role::TextInput)
        .map(|(_, node)| node)
        .expect("models folder field")
}

fn centre(rect: egui::accesskit::Rect) -> Pos2 {
    pos2(
        ((rect.x0 + rect.x1) / 2.0) as f32,
        ((rect.y0 + rect.y1) / 2.0) as f32,
    )
}

fn click(ctx: &egui::Context, app: &mut RigWerkApp, at: Pos2) {
    frame(
        ctx,
        app,
        vec![
            Event::PointerMoved(at),
            Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::default(),
            },
        ],
    );
    frame(
        ctx,
        app,
        vec![Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::default(),
        }],
    );
}

struct ReleaseCtrlV;

impl Drop for ReleaseCtrlV {
    fn drop(&mut self) {
        set_ctrl_v_for_test(false);
    }
}

#[test]
fn folder_row_lines_up() {
    let ctx = styled();
    let mut app = blank_app();
    let tree = frame(&ctx, &mut app, vec![]);
    let paste = bounds(&tree, "Paste");
    let browse = bounds(&tree, "Browse");
    let field = text_field(&tree).bounds().expect("field bounds");
    assert!(
        (paste.y0 - browse.y0).abs() < 1.0 && (paste.y1 - browse.y1).abs() < 1.0,
        "Paste {paste:?} and Browse {browse:?} are not the same height"
    );
    assert!(
        (paste.y0 - field.y0).abs() < 1.0 && (paste.y1 - field.y1).abs() < 1.0,
        "Paste {paste:?} and the path field {field:?} are not on one row"
    );
}

#[test]
fn pasting_a_quoted_path_uses_the_folder() {
    let (dir, path) = models_folder_with_space("paste");
    let ctx = styled();
    let mut app = blank_app();
    let tree = frame(&ctx, &mut app, vec![]);
    let at = centre(text_field(&tree).bounds().expect("field bounds"));
    click(&ctx, &mut app, at);
    frame(&ctx, &mut app, vec![Event::Paste(format!("\"{path}\""))]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(app.nam_folder, path);
}

fn type_chars(ctx: &egui::Context, app: &mut RigWerkApp, text: &str) {
    for ch in text.chars() {
        frame(ctx, app, vec![Event::Text(ch.to_string())]);
    }
}

fn enter() -> Event {
    Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

fn models_folder_with_space(tag: &str) -> (std::path::PathBuf, String) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("rigwerk nam {tag} {}-{serial}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp folder");
    let path = dir.to_string_lossy().into_owned();
    (dir, path)
}

fn escape() -> Event {
    Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

#[test]
fn typing_a_models_path_keeps_its_space_and_scans_once_on_enter() {
    let (dir, path) = models_folder_with_space("enter");
    let ctx = styled();
    let mut app = blank_app();
    let tree = frame(&ctx, &mut app, Vec::new());
    click(
        &ctx,
        &mut app,
        centre(text_field(&tree).bounds().expect("field bounds")),
    );
    type_chars(&ctx, &mut app, &path);
    assert!(app.nam_folder.is_empty(), "typed characters are a draft");
    assert!(
        app.nam_catalog.folder.is_empty(),
        "a keystroke scanned the folder"
    );
    reset_nam_scan_count_for_test();
    frame(&ctx, &mut app, vec![enter()]);
    let scans = nam_scan_count_for_test();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(app.nam_folder, path);
    assert!(app.nam_folder.contains(' '));
    assert_eq!(app.nam_catalog.folder, path);
    assert_eq!(scans, 1, "the commit scanned once");
}

#[test]
fn leaving_the_models_folder_commits_the_draft() {
    let (dir, path) = models_folder_with_space("focus");
    let ctx = styled();
    let mut app = blank_app();
    let tree = frame(&ctx, &mut app, Vec::new());
    click(
        &ctx,
        &mut app,
        centre(text_field(&tree).bounds().expect("field bounds")),
    );
    type_chars(&ctx, &mut app, &path);
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique("elsewhere")));
    frame(&ctx, &mut app, Vec::new());
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(app.nam_folder, path);
}

#[test]
fn escape_drops_the_models_draft_without_closing_the_sheet() {
    let (dir, path) = models_folder_with_space("escape");
    let ctx = styled();
    let mut app = blank_app();
    let sheet = Sheet::Nam { path: 0, index: 0 };
    app.open_sheet(sheet);
    let _ = app_frame(&ctx, &mut app, Vec::new());
    let tree = app_frame(&ctx, &mut app, Vec::new());
    let at = centre(text_field(&tree).bounds().expect("field bounds"));
    app_frame(
        &ctx,
        &mut app,
        vec![
            Event::PointerMoved(at),
            Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::default(),
            },
        ],
    );
    app_frame(
        &ctx,
        &mut app,
        vec![Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::default(),
        }],
    );
    for ch in path.chars() {
        app_frame(&ctx, &mut app, vec![Event::Text(ch.to_string())]);
    }
    app_frame(&ctx, &mut app, vec![escape()]);
    let tree = app_frame(&ctx, &mut app, Vec::new());
    let shown = text_field(&tree).value().map(str::to_owned);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(app.chrome.sheet, Some(sheet), "Escape closed the sheet");
    assert!(app.nam_folder.is_empty(), "Escape committed the draft");
    assert_eq!(
        shown.as_deref(),
        Some(""),
        "Escape kept the draft on screen"
    );
}

#[test]
fn a_new_models_folder_drops_the_draft_and_scans_once() {
    let (draft_dir, draft) = models_folder_with_space("draft");
    let (target_dir, target) = models_folder_with_space("target");
    let ctx = styled();
    let mut app = blank_app();
    app.open_sheet(Sheet::Nam { path: 0, index: 0 });
    let tree = frame(&ctx, &mut app, Vec::new());
    click(
        &ctx,
        &mut app,
        centre(text_field(&tree).bounds().expect("field bounds")),
    );
    type_chars(&ctx, &mut app, &draft);
    assert!(app.nam_folder.is_empty(), "the draft is uncommitted");

    app.set_models_folder(target.clone());
    reset_nam_scan_count_for_test();
    let tree = frame(&ctx, &mut app, Vec::new());
    let scans = nam_scan_count_for_test();
    let shown = text_field(&tree).value().map(str::to_owned);
    let _ = std::fs::remove_dir_all(&draft_dir);
    let _ = std::fs::remove_dir_all(&target_dir);
    assert_eq!(scans, 1, "the new folder scanned once");
    assert_eq!(
        shown.as_deref(),
        Some(target.as_str()),
        "the sheet still showed the old draft"
    );
}

#[test]
fn ctrl_v_does_not_steal_from_another_field() {
    let _release = ReleaseCtrlV;
    set_ctrl_v_for_test(true);
    let ctx = styled();
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique("elsewhere")));
    let mut app = blank_app();
    frame(&ctx, &mut app, vec![]);
    assert!(
        app.nam_folder.is_empty(),
        "stole a paste: {}",
        app.nam_folder
    );
    assert!(
        app.log.is_empty(),
        "read the clipboard while another field was focused"
    );
}

#[test]
fn ctrl_v_without_an_egui_event_pastes_once() {
    let _release = ReleaseCtrlV;
    set_ctrl_v_for_test(true);
    let ctx = styled();
    let mut app = blank_app();
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);
    let logs = app.log.len();
    assert!(
        logs <= 1,
        "a held Ctrl+V pasted on more than one frame ({logs} logs)"
    );
    assert!(
        !app.nam_folder.is_empty() || logs == 1,
        "Ctrl+V did not read the clipboard"
    );
    set_ctrl_v_for_test(false);
    frame(&ctx, &mut app, vec![]);
    set_ctrl_v_for_test(true);
    frame(&ctx, &mut app, vec![]);
    if logs == 1 {
        assert_eq!(
            app.log.len(),
            2,
            "releasing Ctrl+V should arm the next press"
        );
        assert!(app.log.iter().all(|entry| entry.text.contains("clipboard")));
    } else {
        assert!(app.log.is_empty());
        assert!(!app.nam_folder.is_empty());
    }
}
