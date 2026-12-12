//! Dashboard screen handlers against a headless `AppWindow`.
//!
//! Expectations come from upstream v5.5.0.0 (unchanged at a52216f5):
//! DashboardManager.cs, DashboardViewModel.cs, ThumbnailPersistentVM.cs and
//! DashboardView.xaml(.cs). The config files are synthetic.

use super::*;
use crate::app_state::{AppState, ConfirmAction};
use crate::test_window::new_app_window;
use std::fs;
use std::path::PathBuf;

fn temp_config_root(test_name: &str) -> PathBuf {
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos().to_string())
        .unwrap_or_else(|_| "time_error".to_string());
    let root = std::env::temp_dir().join(format!("d4lc-dashboard-{test_name}-{suffix}"));
    fs::create_dir_all(root.join("Config")).unwrap_or_else(|error| panic!("{error}"));
    root
}

fn write_dashboard(root: &std::path::Path, text: &str) {
    fs::write(root.join(d4lc_config::DASHBOARD_PATH), text)
        .unwrap_or_else(|error| panic!("{error}"));
}

fn stored(root: &std::path::Path) -> Vec<d4lc_config::ThumbnailPersistent> {
    d4lc_config::load_dashboard_thumbnails_and_save(root).unwrap_or_else(|error| panic!("{error}"))
}

fn rows(app: &AppWindow) -> Vec<(String, bool, bool)> {
    use slint::Model;
    app.get_dashboard_thumbnails()
        .iter()
        .map(|row| (row.name.to_string(), row.enabled, row.selected))
        .collect()
}

fn opened(test_name: &str, file: &str) -> (AppWindow, AppState, PathBuf) {
    let app = new_app_window();
    let root = temp_config_root(test_name);
    write_dashboard(&root, file);
    let mut state = AppState::default_startup();
    hydrate_dashboard(&app, &mut state, &root);
    (app, state, root)
}

const TWO: &str = r#"[{"Name":"Minimap","IsEnabled":false},{"Name":"Buffs","SourceWidth":100,"SourceHeight":50}]"#;

#[test]
fn startup_loads_sorts_and_projects_the_thumbnails() {
    let (app, state, root) = opened("startup", TWO);
    assert_eq!(
        rows(&app),
        vec![
            ("Buffs".to_string(), true, true),
            ("Minimap".to_string(), false, false)
        ]
    );
    assert_eq!(state.dashboard.selected_name(), Some("Buffs"));
    assert_eq!(app.get_dashboard_source_width(), 100.0);
    assert!(app.get_dashboard_fields_enabled());
    assert!(app.get_dashboard_source_active());
    assert!(!app.get_dashboard_destination_active());
    // LoadThumbnails writes the sorted list back.
    let names: Vec<String> = stored(&root).into_iter().map(|item| item.name).collect();
    assert_eq!(names, ["Buffs", "Minimap"]);
    assert!(fs::read_to_string(root.join(d4lc_config::DASHBOARD_PATH))
        .unwrap_or_default()
        .starts_with("[\n  {\n    \"Name\": \"Buffs\""));
}

#[test]
fn an_unreadable_file_is_reported_and_never_overwritten() {
    let (app, mut state, root) = opened("unreadable", "{ broken");
    assert!(rows(&app).is_empty());
    assert!(state
        .logging
        .messages
        .iter()
        .any(|entry| entry.message.contains("Dashboard.json")));
    handle_dashboard_name_edited(&app, &mut state, "Buffs");
    assert!(handle_dashboard_add(&app, &mut state, &root).is_err());
    assert_eq!(
        fs::read_to_string(root.join(d4lc_config::DASHBOARD_PATH)).unwrap_or_default(),
        "{ broken"
    );
}

#[test]
fn add_persists_and_follows_the_can_add_gate() {
    let (app, mut state, root) = opened("add", TWO);
    assert!(!app.get_dashboard_can_add());
    handle_dashboard_name_edited(&app, &mut state, "Buffs");
    assert!(!app.get_dashboard_can_add(), "the name is taken");
    handle_dashboard_name_edited(&app, &mut state, "Altars");
    assert!(app.get_dashboard_can_add());
    handle_dashboard_add(&app, &mut state, &root).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(rows(&app)[0], ("Altars".to_string(), true, false));
    assert_eq!(state.dashboard.selected_name(), Some("Buffs"));
    let names: Vec<String> = stored(&root).into_iter().map(|item| item.name).collect();
    assert_eq!(names, ["Altars", "Buffs", "Minimap"]);
}

#[test]
fn select_and_right_click_toggle_persist() {
    let (app, mut state, root) = opened("toggle", TWO);
    handle_dashboard_select(&app, &mut state, "Minimap");
    assert_eq!(rows(&app)[1], ("Minimap".to_string(), false, true));
    handle_dashboard_toggle_enabled(&app, &mut state, &root, "Minimap");
    assert_eq!(rows(&app)[1], ("Minimap".to_string(), true, true));
    assert!(stored(&root)[1].is_enabled);
}

#[test]
fn delete_asks_with_the_upstream_prompt_and_only_yes_deletes() {
    let (app, mut state, root) = opened("delete", TWO);
    handle_dashboard_delete(&app, &mut state, "Buffs");
    assert!(app.get_dialog_visible());
    assert_eq!(app.get_dialog_id().to_string(), "confirm");
    assert_eq!(app.get_dialog_title().to_string(), "Confirm deletion");
    assert_eq!(
        app.get_dialog_message().to_string(),
        "Are you sure you want to delete thumbnail: 'Buffs'?"
    );
    assert_eq!(
        state.dialog.confirm,
        Some(ConfirmAction::DeleteThumbnail {
            name: "Buffs".to_string()
        })
    );
    crate::actions::dialogs::handle_cancel(&app, &mut state);
    assert_eq!(rows(&app).len(), 2, "No keeps the thumbnail");
    assert_eq!(stored(&root).len(), 2);

    handle_dashboard_delete(&app, &mut state, "Buffs");
    crate::actions::dialogs::handle_confirm(&app, &mut state, &root)
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(!app.get_dialog_visible());
    assert_eq!(rows(&app), vec![("Minimap".to_string(), false, true)]);
    let names: Vec<String> = stored(&root).into_iter().map(|item| item.name).collect();
    assert_eq!(names, ["Minimap"]);
}

#[test]
fn field_edits_persist_with_the_aspect_ratio() {
    let (app, mut state, root) = opened("fields", TWO);
    // Buffs: source 100x50, destination 50x50. Destination W 81 -> H 40.5
    // rounds to even 40.
    handle_dashboard_field_edited(&app, &mut state, &root, 6, 81.0);
    assert_eq!(app.get_dashboard_destination_width(), 81.0);
    assert_eq!(app.get_dashboard_destination_height(), 40.0);
    let saved = &stored(&root)[0];
    assert_eq!(
        (saved.destination_width, saved.destination_height),
        (81, 40)
    );
    // Out of range values clamp like NumericUpDown.
    handle_dashboard_field_edited(&app, &mut state, &root, 8, 999.0);
    assert_eq!(stored(&root)[0].opacity, 255);
    assert_eq!(app.get_dashboard_opacity_value(), 255.0);
}

#[test]
fn source_destination_toggles_stay_exclusive_in_the_ui() {
    let (app, mut state, _root) = opened("toggles", TWO);
    handle_dashboard_destination_toggled(&app, &mut state, true);
    assert!(app.get_dashboard_destination_active());
    assert!(!app.get_dashboard_source_active());
    handle_dashboard_source_toggled(&app, &mut state, true);
    assert!(app.get_dashboard_source_active());
    assert!(!app.get_dashboard_destination_active());
    handle_dashboard_show_all_toggled(&app, &mut state, true);
    assert!(app.get_dashboard_show_all());
}

#[test]
fn mouse_drag_and_double_click_move_the_active_rectangle() {
    let (app, mut state, root) = opened("mouse", TWO);
    // A synthetic 200x100 screenshot shown at half size.
    state.dashboard_image = Some(d4lc_gui::dashboard::DashboardImageSize {
        width: 200,
        height: 100,
    });
    handle_dashboard_pointer_double_clicked(&app, &mut state, &root, 20.0, 10.0, 100.0, 50.0);
    assert_eq!(app.get_dashboard_source_x(), 40.0);
    assert_eq!(stored(&root)[0].source_position_x, 40);

    handle_dashboard_pointer_pressed(&app, &mut state, 20.0, 10.0, 100.0, 50.0);
    handle_dashboard_pointer_moved(&app, &mut state, 30.0, 40.0, 100.0, 50.0);
    // dx = 20 px, dy = 60 px; the 100x50 source stays inside 200x100.
    assert_eq!(app.get_dashboard_source_x(), 60.0);
    assert_eq!(app.get_dashboard_source_y(), 50.0);
    handle_dashboard_pointer_released(&app, &mut state, &root);
    let saved = &stored(&root)[0];
    assert_eq!((saved.source_position_x, saved.source_position_y), (60, 50));

    use slint::Model;
    let outlines: Vec<(f32, i32)> = app
        .get_dashboard_outlines()
        .iter()
        .map(|outline| (outline.x, outline.kind))
        .collect();
    assert_eq!(outlines, vec![(0.0, 1), (60.0, 2)]);
}

#[test]
fn the_overlay_toggle_without_a_game_window_stays_off_and_unlocks() {
    let (app, mut state, _root) = opened("overlay", TWO);
    let result = handle_dashboard_toggle_overlay(&app, &mut state, false);
    assert_eq!(
        result,
        d4lc_gui::dashboard::DashboardOverlayToggle::NoGameWindow
    );
    assert!(!app.get_dashboard_overlay_enabled());
    assert!(app.get_dashboard_fields_enabled());
    let result = handle_dashboard_toggle_overlay(&app, &mut state, true);
    assert!(matches!(
        result,
        d4lc_gui::dashboard::DashboardOverlayToggle::Started(ref started) if started.len() == 1
    ));
    assert!(app.get_dashboard_overlay_enabled());
    assert!(!app.get_dashboard_fields_enabled(), "editing is locked");
}

#[test]
fn a_stored_screenshot_is_shown_on_open() {
    // InitScreenshot reads Images/Dashboard/Screenshot.png when it exists.
    let app = new_app_window();
    let root = temp_config_root("screenshot");
    let path = dashboard_screenshot_path(&root);
    fs::create_dir_all(path.parent().unwrap_or(&root)).unwrap_or_else(|error| panic!("{error}"));
    // Synthetic 3x2 PNG (all pixels opaque grey).
    let image = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(3, 2);
    write_png(&path, image.as_bytes(), 3, 2);
    let mut state = AppState::default_startup();
    hydrate_dashboard(&app, &mut state, &root);
    assert!(app.get_dashboard_has_screenshot());
    assert_eq!(
        (
            app.get_dashboard_image_width(),
            app.get_dashboard_image_height()
        ),
        (3.0, 2.0)
    );
    assert_eq!(
        state.dashboard_image,
        Some(d4lc_gui::dashboard::DashboardImageSize {
            width: 3,
            height: 2
        })
    );
}

/// Minimal PNG writer for the fixture (stored, uncompressed deflate).
fn write_png(path: &std::path::Path, rgba: &[u8], width: u32, height: u32) {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn adler32(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in bytes {
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    }
    let mut raw = Vec::new();
    let stride = usize::try_from(width).unwrap_or(0) * 4;
    for row in rgba.chunks(stride) {
        raw.push(0);
        raw.extend(
            row.iter()
                .enumerate()
                .map(|(index, &value)| if index % 4 == 3 { 255 } else { value.max(128) }),
        );
    }
    let mut zlib = vec![0x78, 0x01, 0x01];
    let length = u16::try_from(raw.len()).unwrap_or(0);
    zlib.extend_from_slice(&length.to_le_bytes());
    zlib.extend_from_slice(&(!length).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    fs::write(path, png).unwrap_or_else(|error| panic!("{error}"));
}

// ── Live overlay (upstream ToggleDashboardOverlayExecute + ThumbnailWindow) ──

/// A stand-in for the running X11 thumbnails: records that it was stopped
/// (dropped).
struct FakeSession(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for FakeSession {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn the_power_button_starts_the_enabled_thumbnails_on_the_game_window() {
    let file = r#"[{"Name":"Buffs","SourcePositionX":5,"SourcePositionY":6,"SourceWidth":100,"SourceHeight":50,"DestinationPositionX":1700,"DestinationPositionY":40,"DestinationWidth":80,"DestinationHeight":40,"Opacity":128},{"Name":"Minimap","IsEnabled":false}]"#;
    let (app, mut state, _root) = opened("power-on", file);
    let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut started_with = None;
    handle_dashboard_power_button_with(
        &app,
        &mut state,
        || Ok(0x0040_0007),
        |window, thumbnails| {
            started_with = Some((window, thumbnails));
            Ok(Box::new(FakeSession(std::sync::Arc::clone(&stopped))))
        },
    );
    let (window, thumbnails) = started_with.unwrap_or_else(|| panic!("thumbnails started"));
    assert_eq!(window, 0x0040_0007);
    assert_eq!(
        thumbnails,
        vec![d4lc_overlay_x11::DashboardThumbnail::new(
            "Buffs",
            d4lc_core::Rect {
                x: 5,
                y: 6,
                width: 100,
                height: 50
            },
            d4lc_core::Rect {
                x: 1700,
                y: 40,
                width: 80,
                height: 40
            },
            128,
        )],
        "only enabled thumbnails, with their stored rectangles and opacity"
    );
    assert!(app.get_dashboard_overlay_enabled());
    assert!(state.dashboard_session.is_some());
    assert!(!app.get_dashboard_fields_enabled(), "the editor is locked");

    // Off: every thumbnail closes (ThumbnailCloseRequestMessage).
    handle_dashboard_power_button_with(
        &app,
        &mut state,
        || Ok(0x0040_0007),
        |_, _| panic!("turning off must not start thumbnails"),
    );
    assert!(stopped.load(std::sync::atomic::Ordering::SeqCst));
    assert!(state.dashboard_session.is_none());
    assert!(!app.get_dashboard_overlay_enabled());
    assert!(app.get_dashboard_fields_enabled());
}

#[test]
fn without_a_game_window_the_overlay_stays_off_and_says_why() {
    let (app, mut state, _root) = opened("power-no-window", TWO);
    handle_dashboard_power_button_with(
        &app,
        &mut state,
        || Err("no X11 display".to_string()),
        |_, _| panic!("no thumbnails without a game window"),
    );
    assert!(!app.get_dashboard_overlay_enabled());
    assert!(state.dashboard_session.is_none());
    assert!(app.get_dashboard_status().contains("no X11 display"));
}

#[test]
fn a_failed_start_unlocks_the_editor_and_reports_it() {
    let (app, mut state, _root) = opened("power-start-fails", TWO);
    handle_dashboard_power_button_with(
        &app,
        &mut state,
        || Ok(7),
        |_, _| Err("create thumbnail window: BadAlloc".to_string()),
    );
    assert!(!app.get_dashboard_overlay_enabled());
    assert!(app.get_dashboard_fields_enabled());
    assert!(state.dashboard_session.is_none());
    assert!(app.get_dashboard_status().contains("BadAlloc"));
    assert!(state
        .logging
        .messages
        .iter()
        .any(|entry| entry.message.contains("BadAlloc")));
}

#[test]
fn thumbnails_that_stop_on_their_own_unlock_the_editor() {
    let (app, mut state, _root) = opened("power-lost-window", TWO);
    let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    handle_dashboard_power_button_with(
        &app,
        &mut state,
        || Ok(7),
        |_, _| Ok(Box::new(FakeSession(std::sync::Arc::clone(&stopped)))),
    );
    assert!(app.get_dashboard_overlay_enabled());
    handle_dashboard_thumbnails_stopped(&app, &mut state, "the game window closed");
    assert!(stopped.load(std::sync::atomic::Ordering::SeqCst));
    assert!(state.dashboard_session.is_none());
    assert!(!app.get_dashboard_overlay_enabled());
    assert!(app
        .get_dashboard_status()
        .contains("the game window closed"));
}
