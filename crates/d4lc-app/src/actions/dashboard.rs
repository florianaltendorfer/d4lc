//! Dashboard screen actions.
//!
//! Upstream reference (Diablo4Companion v5.5.0.0, unchanged at a52216f5):
//! `DashboardViewModel.cs` (commands, `InitScreenshot`,
//! `UpdateScreenshotExecute`, `ToggleDashboardOverlayExecute`),
//! `DashboardView.xaml.cs` (mouse handling) and `DashboardManager.cs`
//! (`Config/Dashboard.json`). The editor state is
//! `d4lc_gui::dashboard::DashboardViewModel`; this module loads and saves
//! the file, projects the state into the Slint properties and forwards the
//! screen's input.
//!
//! Linux adaptations:
//! - The screenshot is `Images/Dashboard/Screenshot.png` under the config
//!   root (upstream `.\Images\Dashboard\Screenshot.png` beside the app),
//!   captured from the game's X11 client window
//!   (`d4lc_capture::capture_selected_window_native`). Upstream copies the
//!   window rectangle including the frame; an X11 frame belongs to the
//!   window manager, so source coordinates are relative to the client
//!   window here (identical for a borderless or fullscreen game).
//! - A drag saves once on release instead of on every mouse move (upstream
//!   saves on each `ThumbnailROIUpdatedMessage`); the saved values are the
//!   same.
//! - An unreadable `Dashboard.json` is reported on the Logging screen and
//!   never overwritten: every save is refused until the file is fixed
//!   (upstream throws while constructing the manager).
//! - The live overlay shows X11 thumbnail windows
//!   (`d4lc_overlay_x11::start_dashboard_thumbnails`, see its module notes):
//!   click-through, destination in screen pixels, source read from the
//!   game's client window. Without a game window the overlay stays off and
//!   the status line says why (upstream returns silently and, when the game
//!   is gone while the overlay is on, leaves its windows open).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use d4lc_gui::dashboard::{
    dashboard_pixel_position, DashboardImageSize, DashboardOverlayToggle, DashboardRoiColor,
    ThumbnailField,
};
use slint::{ModelRc, SharedString, VecModel};

use crate::app_state::{AppState, ConfirmAction};
use crate::{AppWindow, DashboardOutline, DashboardThumbnailRow};

/// Upstream `.\Images\Dashboard\Screenshot.png`, under the config root.
pub fn dashboard_screenshot_path(config_root: &Path) -> PathBuf {
    config_root
        .join("Images")
        .join("Dashboard")
        .join("Screenshot.png")
}

const FIELDS: [ThumbnailField; 9] = [
    ThumbnailField::SourceX,
    ThumbnailField::SourceY,
    ThumbnailField::SourceWidth,
    ThumbnailField::SourceHeight,
    ThumbnailField::DestinationX,
    ThumbnailField::DestinationY,
    ThumbnailField::DestinationWidth,
    ThumbnailField::DestinationHeight,
    ThumbnailField::Opacity,
];

/// Startup: `DashboardManager.LoadThumbnails` (read, sort, write back),
/// `InitThumbnails` and `InitScreenshot`.
pub fn hydrate_dashboard(app: &AppWindow, state: &mut AppState, config_root: &Path) {
    match d4lc_config::load_dashboard_thumbnails_and_save(config_root) {
        Ok(thumbnails) => {
            state.dashboard = d4lc_gui::dashboard::DashboardViewModel::new(thumbnails);
            state.dashboard_load_error = None;
        }
        Err(error) => {
            let message = format!(
                "Dashboard: {error}; the thumbnail list is not saved until the file is fixed."
            );
            state.append_log_message(message.clone(), crate::clock::hh_mm_now());
            state.dashboard = d4lc_gui::dashboard::DashboardViewModel::new(Vec::new());
            state.dashboard_load_error = Some(message);
        }
    }
    load_screenshot(app, state, config_root);
    project_dashboard(app, state);
}

/// `InitScreenshot`: show the stored screenshot when it exists.
fn load_screenshot(app: &AppWindow, state: &mut AppState, config_root: &Path) {
    let path = dashboard_screenshot_path(config_root);
    if !path.is_file() {
        return;
    }
    match slint::Image::load_from_path(&path) {
        Ok(image) => {
            let size = image.size();
            state.dashboard_image = Some(DashboardImageSize {
                width: i32::try_from(size.width).unwrap_or(i32::MAX),
                height: i32::try_from(size.height).unwrap_or(i32::MAX),
            });
            app.set_dashboard_screenshot(image);
            app.set_dashboard_has_screenshot(true);
        }
        Err(error) => {
            state.append_log_message(
                format!("Dashboard: could not load {}: {error:?}", path.display()),
                crate::clock::hh_mm_now(),
            );
        }
    }
}

/// Project the dashboard state into the Slint properties.
pub fn project_dashboard(app: &AppWindow, state: &AppState) {
    let dashboard = &state.dashboard;
    let selected = dashboard.selected_name();
    let rows: Vec<DashboardThumbnailRow> = dashboard
        .thumbnails()
        .iter()
        .map(|thumbnail| DashboardThumbnailRow {
            name: SharedString::from(thumbnail.name.as_str()),
            enabled: thumbnail.is_enabled,
            selected: selected == Some(thumbnail.name.as_str()),
        })
        .collect();
    app.set_dashboard_thumbnails(ModelRc::from(Rc::new(VecModel::from(rows))));
    if app.get_dashboard_thumbnail_name().as_str() != dashboard.thumbnail_name() {
        app.set_dashboard_thumbnail_name(dashboard.thumbnail_name().into());
    }
    app.set_dashboard_can_add(dashboard.can_add_thumbnail());
    app.set_dashboard_overlay_enabled(dashboard.is_overlay_enabled());
    app.set_dashboard_fields_enabled(dashboard.are_fields_enabled());
    app.set_dashboard_source_active(dashboard.is_source_roi_active());
    app.set_dashboard_destination_active(dashboard.is_destination_roi_active());
    app.set_dashboard_show_all(dashboard.is_show_all_rois_active());

    let value = |field: ThumbnailField| {
        dashboard
            .selected_thumbnail()
            .map_or(0.0, |thumbnail| field.value(thumbnail) as f32)
    };
    app.set_dashboard_source_x(value(ThumbnailField::SourceX));
    app.set_dashboard_source_y(value(ThumbnailField::SourceY));
    app.set_dashboard_source_width(value(ThumbnailField::SourceWidth));
    app.set_dashboard_source_height(value(ThumbnailField::SourceHeight));
    app.set_dashboard_destination_x(value(ThumbnailField::DestinationX));
    app.set_dashboard_destination_y(value(ThumbnailField::DestinationY));
    app.set_dashboard_destination_width(value(ThumbnailField::DestinationWidth));
    app.set_dashboard_destination_height(value(ThumbnailField::DestinationHeight));
    app.set_dashboard_opacity_value(value(ThumbnailField::Opacity));

    let (width, height) = state.dashboard_image.map_or((0.0, 0.0), |image| {
        (image.width as f32, image.height as f32)
    });
    app.set_dashboard_image_width(width);
    app.set_dashboard_image_height(height);
    let outlines: Vec<DashboardOutline> = dashboard
        .roi_outlines()
        .into_iter()
        .map(|outline| DashboardOutline {
            x: outline.x as f32,
            y: outline.y as f32,
            width: outline.width as f32,
            height: outline.height as f32,
            kind: match outline.color {
                DashboardRoiColor::Blue => 0,
                DashboardRoiColor::Green => 1,
                DashboardRoiColor::Red => 2,
            },
        })
        .collect();
    app.set_dashboard_outlines(ModelRc::from(Rc::new(VecModel::from(outlines))));
}

/// `DashboardManager.SaveThumbnails` after a change.
fn save(state: &mut AppState, config_root: &Path) -> Result<(), String> {
    if let Some(error) = &state.dashboard_load_error {
        return Err(error.clone());
    }
    d4lc_config::save_dashboard_thumbnails(config_root, state.dashboard.thumbnails_mut_for_save())
}

/// Save and report a failure on the Logging screen and the status line.
fn save_or_report(app: &AppWindow, state: &mut AppState, config_root: &Path) -> Result<(), String> {
    let result = save(state, config_root);
    match &result {
        Ok(()) => app.set_dashboard_status(SharedString::default()),
        Err(error) => {
            let message = format!("Dashboard not saved: {error}");
            state.append_log_message(message.clone(), crate::clock::hh_mm_now());
            app.set_dashboard_status(message.into());
        }
    }
    result
}

/// The name box (`ThumbnailName`, UpdateSourceTrigger=PropertyChanged).
/// Ignored while the overlay is on (the box is disabled).
pub fn handle_dashboard_name_edited(app: &AppWindow, state: &mut AppState, text: &str) {
    if state.dashboard.is_editing_enabled() {
        state.dashboard.set_thumbnail_name(text);
    }
    project_dashboard(app, state);
}

/// `AddThumbnailCommand`.
///
/// # Errors
///
/// Returns the save error; the thumbnail stays in the list then.
pub fn handle_dashboard_add(
    app: &AppWindow,
    state: &mut AppState,
    config_root: &Path,
) -> Result<(), String> {
    if !state.dashboard.add_thumbnail() {
        project_dashboard(app, state);
        return Ok(());
    }
    let result = save_or_report(app, state, config_root);
    project_dashboard(app, state);
    result
}

/// `SetSelectedThumbnailEditCommand` (left click).
pub fn handle_dashboard_select(app: &AppWindow, state: &mut AppState, name: &str) {
    state.dashboard.select(name);
    project_dashboard(app, state);
}

/// `SetSelectedThumbnailEditToggleCommand` (right click).
pub fn handle_dashboard_toggle_enabled(
    app: &AppWindow,
    state: &mut AppState,
    config_root: &Path,
    name: &str,
) {
    if state.dashboard.toggle_enabled(name) {
        let _ = save_or_report(app, state, config_root);
    }
    project_dashboard(app, state);
}

/// `RemoveThumbnailCommand`: ask first (`ShowMessageAsync` with
/// `rsCapConfirmDelete` / `rsMsgConfirmDeleteThumbnail`).
pub fn handle_dashboard_delete(app: &AppWindow, state: &mut AppState, name: &str) {
    if state.dashboard.request_delete(name) {
        crate::actions::dialogs::open_confirm(
            app,
            state,
            ConfirmAction::DeleteThumbnail {
                name: name.to_string(),
            },
        );
    }
}

/// The affirmative answer of the delete prompt.
///
/// # Errors
///
/// Returns the save error.
pub fn handle_confirm_delete_thumbnail(
    app: &AppWindow,
    state: &mut AppState,
    config_root: &Path,
    name: &str,
) -> Result<(), String> {
    if state.dashboard.pending_delete() != Some(name) && !state.dashboard.request_delete(name) {
        project_dashboard(app, state);
        return Ok(());
    }
    let result = if state.dashboard.confirm_delete() {
        save_or_report(app, state, config_root)
    } else {
        Ok(())
    };
    project_dashboard(app, state);
    result
}

/// The negative answer (or a closed prompt) drops the pending deletion.
pub fn handle_cancel_delete_thumbnail(state: &mut AppState) {
    state.dashboard.cancel_delete();
}

/// `IsSourceROIActive` switch.
pub fn handle_dashboard_source_toggled(app: &AppWindow, state: &mut AppState, active: bool) {
    state.dashboard.set_source_roi_active(active);
    project_dashboard(app, state);
}

/// `IsDestinationROIActive` switch.
pub fn handle_dashboard_destination_toggled(app: &AppWindow, state: &mut AppState, active: bool) {
    state.dashboard.set_destination_roi_active(active);
    project_dashboard(app, state);
}

/// `IsShowAllROIsActive` switch.
pub fn handle_dashboard_show_all_toggled(app: &AppWindow, state: &mut AppState, active: bool) {
    state.dashboard.set_show_all_rois(active);
    project_dashboard(app, state);
}

/// A numeric field commit. `index` follows the screen's field order
/// (source X, Y, W, H, destination X, Y, W, H, opacity).
pub fn handle_dashboard_field_edited(
    app: &AppWindow,
    state: &mut AppState,
    config_root: &Path,
    index: i32,
    value: f32,
) {
    let field = usize::try_from(index)
        .ok()
        .and_then(|index| FIELDS.get(index));
    if let Some(&field) = field {
        // `NumericUpDown` holds whole numbers; a typed fraction rounds.
        let value = value.round().clamp(i32::MIN as f32, i32::MAX as f32) as i32;
        if state.dashboard.set_field(field, value) {
            let _ = save_or_report(app, state, config_root);
        }
    }
    project_dashboard(app, state);
}

fn pixel(
    state: &AppState,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> Option<d4lc_gui::dashboard::DashboardPixel> {
    let image = state.dashboard_image?;
    dashboard_pixel_position(
        (f64::from(x), f64::from(y)),
        (f64::from(width), f64::from(height)),
        image,
    )
}

/// Left button down on the screenshot (`ScreenshotImage_MouseLeftButtonDown`,
/// single click): start dragging the active rectangle.
pub fn handle_dashboard_pointer_pressed(
    app: &AppWindow,
    state: &mut AppState,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) {
    if let Some(pixel) = pixel(state, x, y, width, height) {
        state.dashboard.begin_drag(pixel);
    }
    project_dashboard(app, state);
}

/// Mouse move while the left button is held (`ScreenshotImage_MouseMove`).
pub fn handle_dashboard_pointer_moved(
    app: &AppWindow,
    state: &mut AppState,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) {
    let (Some(pixel), Some(image)) = (pixel(state, x, y, width, height), state.dashboard_image)
    else {
        return;
    };
    if state.dashboard.drag_to(pixel, image) {
        project_dashboard(app, state);
    }
}

/// Left button up (`ScreenshotImage_MouseLeftButtonUp`): stop dragging and
/// save the final position.
pub fn handle_dashboard_pointer_released(
    app: &AppWindow,
    state: &mut AppState,
    config_root: &Path,
) {
    if state.dashboard.is_dragging() {
        state.dashboard.end_drag();
        let _ = save_or_report(app, state, config_root);
    }
    project_dashboard(app, state);
}

/// A double click (`ClickCount == 2`) puts the active rectangle at the
/// clicked pixel.
pub fn handle_dashboard_pointer_double_clicked(
    app: &AppWindow,
    state: &mut AppState,
    config_root: &Path,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) {
    if let Some(pixel) = pixel(state, x, y, width, height) {
        if state.dashboard.double_click(pixel) {
            let _ = save_or_report(app, state, config_root);
        }
    }
    project_dashboard(app, state);
}

/// `ToggleDashboardOverlayCommand`. `game_window_found` is the lookup of
/// the Diablo IV window; the caller starts or stops the thumbnails from the
/// returned result.
pub fn handle_dashboard_toggle_overlay(
    app: &AppWindow,
    state: &mut AppState,
    game_window_found: bool,
) -> DashboardOverlayToggle {
    let result = state.dashboard.toggle_overlay(game_window_found);
    if result == DashboardOverlayToggle::NoGameWindow {
        // Upstream returns silently; the port says why nothing happened.
        app.set_dashboard_status("No Diablo IV window found.".into());
    } else {
        app.set_dashboard_status(SharedString::default());
    }
    project_dashboard(app, state);
    result
}

/// The thumbnails stopped without the button (game window gone, overlay
/// failure): unlock the editor.
pub fn handle_dashboard_overlay_stopped(app: &AppWindow, state: &mut AppState, reason: &str) {
    state.dashboard.overlay_stopped();
    if !reason.is_empty() {
        state.append_log_message(format!("Dashboard: {reason}"), crate::clock::hh_mm_now());
        app.set_dashboard_status(reason.into());
    }
    project_dashboard(app, state);
}

/// `UpdateScreenshotCommand` with an already captured frame (RGBA rows):
/// write `Images/Dashboard/Screenshot.png`, then `InitScreenshot`.
///
/// # Errors
///
/// Returns the encode or write error; the previous screenshot stays.
pub fn store_dashboard_screenshot(
    app: &AppWindow,
    state: &mut AppState,
    config_root: &Path,
    png: &[u8],
) -> Result<(), String> {
    let path = dashboard_screenshot_path(config_root);
    let directory = path
        .parent()
        .ok_or_else(|| format!("no directory for {}", path.display()))?;
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("could not create {}: {error}", directory.display()))?;
    let staged = path.with_extension("png.partial");
    std::fs::write(&staged, png)
        .and_then(|()| std::fs::rename(&staged, &path))
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    load_screenshot(app, state, config_root);
    project_dashboard(app, state);
    Ok(())
}

/// `UpdateScreenshotCommand`: capture the Diablo IV window and store it.
pub fn handle_dashboard_update_screenshot(
    app: &AppWindow,
    state: &mut AppState,
    config_root: &Path,
) {
    let result = capture_game_window_png()
        .and_then(|png| store_dashboard_screenshot(app, state, config_root, &png));
    match result {
        Ok(()) => app.set_dashboard_status(SharedString::default()),
        Err(error) => {
            let message = format!("Dashboard screenshot failed: {error}");
            state.append_log_message(message.clone(), crate::clock::hh_mm_now());
            app.set_dashboard_status(message.into());
        }
    }
}

#[cfg(feature = "real-runtime")]
fn capture_game_window_png() -> Result<Vec<u8>, String> {
    let query = crate::actions::debug::screenshot::default_window_query();
    let result = d4lc_capture::capture_selected_window_native(&query)
        .map_err(|error| format!("window capture failed: {error}"))?;
    d4lc_debug::encode_png_rgba_from_bgra(&result.frame)
        .map_err(|error| format!("PNG encoding failed: {error}"))
}

#[cfg(not(feature = "real-runtime"))]
fn capture_game_window_png() -> Result<Vec<u8>, String> {
    Err("window capture needs a build with the real-runtime feature".to_string())
}

// ── Live overlay ────────────────────────────────────────────────────────

/// Refresh interval of the X11 thumbnails (about 30 frames per second;
/// upstream's DWM thumbnails follow the compositor).
pub const DASHBOARD_THUMBNAIL_REFRESH: std::time::Duration = std::time::Duration::from_millis(33);

/// The running thumbnails (an opaque handle: dropping the last reference
/// closes every thumbnail window).
#[derive(Clone, Default)]
pub struct DashboardSession(Option<std::sync::Arc<dyn Send + Sync>>);

impl DashboardSession {
    pub fn is_some(&self) -> bool {
        self.0.is_some()
    }

    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }
}

impl std::fmt::Debug for DashboardSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(if self.is_some() {
            "DashboardSession(running)"
        } else {
            "DashboardSession(none)"
        })
    }
}

impl PartialEq for DashboardSession {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(left), Some(right)) => std::sync::Arc::ptr_eq(left, right),
            _ => false,
        }
    }
}

/// A thumbnail of the editor as the overlay shows it. Opacity is clamped
/// to the DWM byte (upstream `(byte)Opacity`; the field allows 0-255).
fn running_thumbnail(
    thumbnail: &d4lc_config::ThumbnailPersistent,
) -> d4lc_overlay_x11::DashboardThumbnail {
    let rect = |x: i32, y: i32, width: i32, height: i32| d4lc_core::Rect {
        x,
        y,
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(height).unwrap_or(0),
    };
    d4lc_overlay_x11::DashboardThumbnail::new(
        &thumbnail.name,
        rect(
            thumbnail.source_position_x,
            thumbnail.source_position_y,
            thumbnail.source_width,
            thumbnail.source_height,
        ),
        rect(
            thumbnail.destination_position_x,
            thumbnail.destination_position_y,
            thumbnail.destination_width,
            thumbnail.destination_height,
        ),
        u8::try_from(thumbnail.opacity.clamp(0, 255)).unwrap_or(u8::MAX),
    )
}

/// `ToggleDashboardOverlayExecute` with the window lookup and the
/// thumbnail start injected. `find` returns the game window's X11 id or why
/// there is none; `start` opens the thumbnails on it.
pub fn handle_dashboard_power_button_with(
    app: &AppWindow,
    state: &mut AppState,
    find: impl FnOnce() -> Result<u32, String>,
    start: impl FnOnce(
        u32,
        Vec<d4lc_overlay_x11::DashboardThumbnail>,
    ) -> Result<Box<dyn Send + Sync>, String>,
) {
    let window = find();
    match handle_dashboard_toggle_overlay(app, state, window.is_ok()) {
        DashboardOverlayToggle::NoGameWindow => {
            state.dashboard_session = DashboardSession::default();
            let reason = window.err().unwrap_or_default();
            app.set_dashboard_status(format!("No Diablo IV window found: {reason}").into());
        }
        DashboardOverlayToggle::Stopped => {
            state.dashboard_session = DashboardSession::default();
            app.set_dashboard_status(SharedString::default());
        }
        DashboardOverlayToggle::Started(thumbnails) => {
            let thumbnails = thumbnails.iter().map(running_thumbnail).collect();
            let started = window.and_then(|window| start(window, thumbnails));
            match started {
                Ok(session) => {
                    state.dashboard_session = DashboardSession(Some(std::sync::Arc::from(session)));
                    app.set_dashboard_status(SharedString::default());
                }
                Err(error) => {
                    state.dashboard_session = DashboardSession::default();
                    handle_dashboard_overlay_stopped(
                        app,
                        state,
                        &format!("the dashboard overlay could not start: {error}"),
                    );
                    return;
                }
            }
        }
    }
    project_dashboard(app, state);
}

/// The thumbnails stopped on their own (game window closed, X11 failure):
/// close what is left and unlock the editor.
pub fn handle_dashboard_thumbnails_stopped(app: &AppWindow, state: &mut AppState, reason: &str) {
    if state.dashboard_session.is_none() {
        // Already closed (turned off meanwhile): nothing is left to report.
        return;
    }
    state.dashboard_session = DashboardSession::default();
    handle_dashboard_overlay_stopped(
        app,
        state,
        &format!("the dashboard overlay stopped: {reason}"),
    );
}

/// The power button in the running app: the Diablo IV X11 window, then the
/// X11 thumbnails. `on_stop` receives the reason when they stop on their
/// own.
#[cfg(feature = "real-runtime")]
pub fn handle_dashboard_power_button(
    app: &AppWindow,
    state: &mut AppState,
    on_stop: d4lc_overlay_x11::ThumbnailStopCallback,
) {
    handle_dashboard_power_button_with(app, state, find_game_window, |window, thumbnails| {
        d4lc_overlay_x11::start_dashboard_thumbnails(
            window,
            thumbnails,
            DASHBOARD_THUMBNAIL_REFRESH,
            on_stop,
        )
        .map(|running| Box::new(running) as Box<dyn Send + Sync>)
    });
}

/// Builds without the live runtime have no X11 thumbnails.
#[cfg(not(feature = "real-runtime"))]
pub fn handle_dashboard_power_button(
    app: &AppWindow,
    state: &mut AppState,
    _on_stop: Box<dyn FnOnce(String) + Send>,
) {
    handle_dashboard_power_button_with(
        app,
        state,
        || Err("this build has no live runtime (real-runtime feature)".to_string()),
        |_, _| Err("this build has no live runtime".to_string()),
    );
}

/// `Process.GetProcessesByName("Diablo IV")` with a main window: the X11
/// window the capture uses (`d4lc_capture::discover_x11_windows`).
#[cfg(feature = "real-runtime")]
fn find_game_window() -> Result<u32, String> {
    let query = crate::actions::debug::screenshot::default_window_query();
    let selection = d4lc_capture::discover_x11_windows(&query)?;
    let selected = selection
        .selected
        .ok_or_else(|| "no X11 window titled Diablo IV".to_string())?;
    u32::try_from(selected.info.id)
        .map_err(|_| format!("window id {:#x} is not an X11 id", selected.info.id))
}

#[cfg(test)]
mod tests;
