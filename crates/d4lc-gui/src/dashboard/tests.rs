use super::*;

// Every expectation below is derived from upstream v5.5.0.0 (unchanged at
// a52216f5): D4Companion/ViewModels/DashboardViewModel.cs,
// ViewModels/Entities/ThumbnailPersistentVM.cs and
// Views/DashboardView.xaml(.cs). The thumbnails are synthetic.

fn thumbnail(name: &str) -> ThumbnailPersistent {
    ThumbnailPersistent {
        name: name.to_string(),
        ..ThumbnailPersistent::default()
    }
}

fn model(names: &[&str]) -> DashboardViewModel {
    DashboardViewModel::new(names.iter().map(|name| thumbnail(name)).collect())
}

fn selected(model: &DashboardViewModel) -> &ThumbnailPersistent {
    model
        .selected_thumbnail()
        .unwrap_or_else(|| panic!("a thumbnail is selected"))
}

#[test]
fn the_first_thumbnail_is_selected_on_open() {
    // InitThumbnails: SelectedThumbnailEdit = Thumbnails.First().
    let opened = model(&["Buffs", "Minimap"]);
    assert_eq!(opened.selected_name(), Some("Buffs"));
    assert!(opened.is_source_roi_active());
    assert!(!opened.is_destination_roi_active());
    assert_eq!(DashboardViewModel::new(Vec::new()).selected_name(), None);
}

#[test]
fn add_needs_a_new_non_empty_name_while_the_overlay_is_off() {
    // CanAddThumbnailExecute: !IsNullOrEmpty(name) && no thumbnail with
    // the same name (ordinal ==) && !IsDashboardOverlayEnabled.
    let mut dashboard = model(&["Buffs"]);
    assert!(!dashboard.can_add_thumbnail());
    dashboard.set_thumbnail_name("Buffs");
    assert!(!dashboard.can_add_thumbnail());
    dashboard.set_thumbnail_name("buffs");
    assert!(dashboard.can_add_thumbnail());
    dashboard.set_thumbnail_name(" ");
    assert!(
        dashboard.can_add_thumbnail(),
        "IsNullOrEmpty, not IsNullOrWhiteSpace"
    );
    dashboard.set_thumbnail_name("Minimap");
    assert_eq!(
        dashboard.toggle_overlay(true),
        DashboardOverlayToggle::Started(vec![thumbnail("Buffs")])
    );
    assert!(!dashboard.can_add_thumbnail());
    assert!(!dashboard.add_thumbnail());
}

#[test]
fn add_inserts_a_default_thumbnail_sorted_and_keeps_the_selection() {
    // AddThumbnailExecute -> DashboardManager.AddThumbnail (sort ordinal,
    // save) -> UpdateThumbnails (re-select the previous name).
    let mut dashboard = model(&["Minimap"]);
    dashboard.set_thumbnail_name("Buffs");
    assert!(dashboard.add_thumbnail());
    let names: Vec<&str> = dashboard
        .thumbnails()
        .iter()
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(names, ["Buffs", "Minimap"]);
    assert_eq!(dashboard.thumbnails()[0], thumbnail("Buffs"));
    assert_eq!(dashboard.selected_name(), Some("Minimap"));
    assert!(!dashboard.can_add_thumbnail(), "the name is taken now");

    let mut empty = DashboardViewModel::new(Vec::new());
    empty.set_thumbnail_name("Buffs");
    assert!(empty.add_thumbnail());
    assert_eq!(
        empty.selected_name(),
        Some("Buffs"),
        "no previous selection: first"
    );
}

#[test]
fn delete_waits_for_the_confirmation() {
    // RemoveThumbnailExecute shows "Confirm deletion" / "Are you sure you
    // want to delete thumbnail: '<name>'?" and removes only on
    // Affirmative; UpdateThumbnails then falls back to the first entry.
    let mut dashboard = model(&["Buffs", "Minimap"]);
    assert!(dashboard.request_delete("Buffs"));
    assert_eq!(dashboard.pending_delete(), Some("Buffs"));
    assert_eq!(
        dashboard.thumbnails().len(),
        2,
        "nothing removed before the answer"
    );
    dashboard.cancel_delete();
    assert_eq!(dashboard.pending_delete(), None);
    assert_eq!(dashboard.thumbnails().len(), 2);

    assert!(dashboard.request_delete("Buffs"));
    assert!(dashboard.confirm_delete());
    let names: Vec<&str> = dashboard
        .thumbnails()
        .iter()
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(names, ["Minimap"]);
    assert_eq!(dashboard.selected_name(), Some("Minimap"));
    assert!(!dashboard.confirm_delete(), "no pending deletion left");

    assert!(dashboard.request_delete("Minimap"));
    assert!(dashboard.confirm_delete());
    assert_eq!(dashboard.selected_name(), None);
    assert!(!dashboard.request_delete("Missing"));
}

#[test]
fn the_list_is_locked_while_the_overlay_is_on() {
    // The thumbnail list's ScrollViewer and the name box are disabled
    // while IsDashboardOverlayEnabled.
    let mut dashboard = model(&["Buffs", "Minimap"]);
    assert!(matches!(
        dashboard.toggle_overlay(true),
        DashboardOverlayToggle::Started(_)
    ));
    assert!(!dashboard.select("Minimap"));
    assert!(!dashboard.toggle_enabled("Buffs"));
    assert!(!dashboard.request_delete("Buffs"));
    assert!(!dashboard.set_source_roi_active(false));
    assert!(!dashboard.set_show_all_rois(true));
    assert_eq!(dashboard.selected_name(), Some("Buffs"));
    assert!(dashboard.thumbnails()[0].is_enabled);
}

#[test]
fn select_and_right_click_toggle() {
    // Left click: SetSelectedThumbnailEdit; right click:
    // SetSelectedThumbnailEditToggle flips IsEnabled and saves.
    let mut dashboard = model(&["Buffs", "Minimap"]);
    assert!(dashboard.select("Minimap"));
    assert_eq!(dashboard.selected_name(), Some("Minimap"));
    assert!(dashboard.toggle_enabled("Buffs"));
    assert!(!dashboard.thumbnails()[0].is_enabled);
    assert_eq!(
        dashboard.selected_name(),
        Some("Minimap"),
        "toggle keeps the selection"
    );
    assert!(dashboard.toggle_enabled("Buffs"));
    assert!(dashboard.thumbnails()[0].is_enabled);
    assert!(!dashboard.select("Missing"));
}

#[test]
fn source_and_destination_toggles_are_exclusive() {
    let mut dashboard = model(&["Buffs"]);
    assert!(dashboard.set_destination_roi_active(true));
    assert!(dashboard.is_destination_roi_active());
    assert!(!dashboard.is_source_roi_active());
    assert!(dashboard.set_source_roi_active(true));
    assert!(!dashboard.is_destination_roi_active());
    assert!(dashboard.set_source_roi_active(false));
    assert!(dashboard.is_destination_roi_active());
}

#[test]
fn destination_follows_the_source_aspect_ratio_with_bankers_rounding() {
    // ThumbnailPersistentVM: (int)Math.Round((double)value * SH / SW);
    // Math.Round(double) rounds half to even.
    let mut dashboard = model(&["Buffs"]);
    assert!(dashboard.set_field(ThumbnailField::SourceWidth, 8));
    // Source width edit keeps the destination width and derives the
    // height: 50 * 50 / 8 = 312.5 rounds to even 312 (not 313).
    assert_eq!(selected(&dashboard).destination_height, 312);
    assert!(dashboard.set_field(ThumbnailField::SourceWidth, 10));
    assert_eq!(selected(&dashboard).destination_height, 250);
    assert!(dashboard.set_field(ThumbnailField::SourceHeight, 5));
    assert_eq!(selected(&dashboard).destination_height, 25);
    assert!(dashboard.set_field(ThumbnailField::DestinationWidth, 5));
    assert_eq!(
        (
            selected(&dashboard).destination_width,
            selected(&dashboard).destination_height
        ),
        (5, 2),
        "5 * 5 / 10 = 2.5 rounds to even 2"
    );
    assert!(dashboard.set_field(ThumbnailField::DestinationWidth, 7));
    assert_eq!(
        selected(&dashboard).destination_height,
        4,
        "3.5 rounds to even 4"
    );
    assert!(dashboard.set_field(ThumbnailField::DestinationHeight, 9));
    assert_eq!(
        (
            selected(&dashboard).destination_width,
            selected(&dashboard).destination_height
        ),
        (18, 9)
    );
    assert!(dashboard.set_field(ThumbnailField::Opacity, 128));
    assert_eq!(selected(&dashboard).opacity, 128);
    assert!(dashboard.set_field(ThumbnailField::SourceX, 12));
    assert!(dashboard.set_field(ThumbnailField::DestinationY, 34));
    assert_eq!(selected(&dashboard).source_position_x, 12);
    assert_eq!(selected(&dashboard).destination_position_y, 34);
}

#[test]
fn numeric_fields_use_the_upstream_ranges() {
    // NumericUpDown limits in DashboardView.xaml: X/Y 0-9999, W/H
    // 5-9999, A 0-255.
    assert_eq!(ThumbnailField::SourceX.range(), (0, 9999));
    assert_eq!(ThumbnailField::DestinationHeight.range(), (5, 9999));
    assert_eq!(ThumbnailField::Opacity.range(), (0, 255));
    let mut dashboard = model(&["Buffs"]);
    assert!(dashboard.set_field(ThumbnailField::SourceWidth, 1));
    assert_eq!(selected(&dashboard).source_width, 5);
    assert!(dashboard.set_field(ThumbnailField::Opacity, 300));
    assert_eq!(selected(&dashboard).opacity, 255);
}

#[test]
fn edits_need_a_selection_and_the_overlay_off() {
    let mut empty = DashboardViewModel::new(Vec::new());
    assert!(!empty.set_field(ThumbnailField::SourceX, 3));
    let mut dashboard = model(&["Buffs"]);
    dashboard.toggle_overlay(true);
    assert!(!dashboard.set_field(ThumbnailField::SourceX, 3));
    assert_eq!(selected(&dashboard).source_position_x, 0);
    assert!(!dashboard.begin_drag(DashboardPixel { x: 1, y: 1 }));
    assert!(!dashboard.double_click(DashboardPixel { x: 1, y: 1 }));
}

#[test]
fn mouse_positions_map_to_clamped_image_pixels() {
    // TryGetPixelPosition: scale = pixel size / displayed size,
    // (int)(position * scale) truncates, clamp to [0, size - 1].
    let image = DashboardImageSize {
        width: 100,
        height: 80,
    };
    let shown = (50.0, 40.0);
    assert_eq!(
        dashboard_pixel_position((24.9, 39.99), shown, image),
        Some(DashboardPixel { x: 49, y: 79 })
    );
    assert_eq!(
        dashboard_pixel_position((50.0, 40.0), shown, image),
        Some(DashboardPixel { x: 99, y: 79 })
    );
    assert_eq!(
        dashboard_pixel_position((-0.4, 0.2), shown, image),
        Some(DashboardPixel { x: 0, y: 0 })
    );
    assert_eq!(
        dashboard_pixel_position((1.0, 1.0), (0.0, 40.0), image),
        None
    );
}

#[test]
fn dragging_moves_the_active_roi_inside_the_image() {
    // ScreenshotImage_MouseMove: new = start ROI + pixel delta, clamped
    // to [0, image size - ROI size] with the active ROI's size.
    let image = DashboardImageSize {
        width: 100,
        height: 80,
    };
    let mut dashboard = model(&["Buffs"]);
    dashboard.set_field(ThumbnailField::SourceX, 10);
    dashboard.set_field(ThumbnailField::SourceY, 10);
    assert!(dashboard.begin_drag(DashboardPixel { x: 20, y: 20 }));
    assert!(dashboard.drag_to(DashboardPixel { x: 25, y: 18 }, image));
    assert_eq!(
        (
            selected(&dashboard).source_position_x,
            selected(&dashboard).source_position_y
        ),
        (15, 8)
    );
    assert!(dashboard.drag_to(DashboardPixel { x: 90, y: 90 }, image));
    assert_eq!(
        (
            selected(&dashboard).source_position_x,
            selected(&dashboard).source_position_y
        ),
        (50, 30)
    );
    assert!(dashboard.drag_to(DashboardPixel { x: 0, y: 0 }, image));
    assert_eq!(
        (
            selected(&dashboard).source_position_x,
            selected(&dashboard).source_position_y
        ),
        (0, 0)
    );
    dashboard.end_drag();
    assert!(
        !dashboard.drag_to(DashboardPixel { x: 30, y: 30 }, image),
        "released"
    );

    // Destination: its own size, and a ROI larger than the image pins to 0.
    dashboard.set_destination_roi_active(true);
    dashboard.set_field(ThumbnailField::DestinationWidth, 200);
    assert!(dashboard.begin_drag(DashboardPixel { x: 0, y: 0 }));
    assert!(dashboard.drag_to(DashboardPixel { x: 40, y: 5 }, image));
    assert_eq!(
        (
            selected(&dashboard).destination_position_x,
            selected(&dashboard).destination_position_y
        ),
        (0, 0)
    );
    assert_eq!(
        selected(&dashboard).source_position_x,
        0,
        "the source stays"
    );
}

#[test]
fn a_double_click_puts_the_active_roi_at_the_pixel() {
    let mut dashboard = model(&["Buffs"]);
    assert!(dashboard.double_click(DashboardPixel { x: 70, y: 60 }));
    assert_eq!(
        (
            selected(&dashboard).source_position_x,
            selected(&dashboard).source_position_y
        ),
        (70, 60)
    );
    dashboard.set_destination_roi_active(true);
    assert!(dashboard.double_click(DashboardPixel { x: 5, y: 6 }));
    assert_eq!(
        (
            selected(&dashboard).destination_position_x,
            selected(&dashboard).destination_position_y
        ),
        (5, 6)
    );
}

#[test]
fn roi_outlines_show_the_selection_and_optionally_all_others() {
    // DrawROIsOnBitmap draws the other thumbnails' destination and
    // source in blue (stroke 4) only while "Show all" is on; the view
    // draws the selected destination (green) and source (red) on top.
    let mut dashboard = model(&["Buffs", "Minimap"]);
    dashboard.set_field(ThumbnailField::SourceX, 7);
    let outlines = dashboard.roi_outlines();
    assert_eq!(
        outlines,
        vec![
            DashboardRoiOutline {
                color: DashboardRoiColor::Green,
                x: 0,
                y: 0,
                width: 50,
                height: 50
            },
            DashboardRoiOutline {
                color: DashboardRoiColor::Red,
                x: 7,
                y: 0,
                width: 50,
                height: 50
            },
        ]
    );
    assert!(dashboard.set_show_all_rois(true));
    let outlines = dashboard.roi_outlines();
    assert_eq!(outlines.len(), 4);
    assert_eq!(outlines[0].color, DashboardRoiColor::Blue);
    assert_eq!(outlines[1].color, DashboardRoiColor::Blue);
    assert_eq!(DashboardRoiColor::Blue.stroke_width(), 4);
    assert!(DashboardViewModel::new(Vec::new())
        .roi_outlines()
        .is_empty());
}

#[test]
fn the_overlay_toggle_needs_a_game_window() {
    // ToggleDashboardOverlayExecute: without a Diablo IV window the
    // overlay is (and stays) off; on shows every enabled thumbnail, off
    // closes them all.
    let mut dashboard = model(&["Buffs", "Minimap"]);
    dashboard.toggle_enabled("Minimap");
    assert_eq!(
        dashboard.toggle_overlay(false),
        DashboardOverlayToggle::NoGameWindow
    );
    assert!(!dashboard.is_overlay_enabled());
    assert_eq!(
        dashboard.toggle_overlay(true),
        DashboardOverlayToggle::Started(vec![thumbnail("Buffs")])
    );
    assert!(dashboard.is_overlay_enabled());
    assert_eq!(
        dashboard.toggle_overlay(true),
        DashboardOverlayToggle::Stopped
    );
    assert!(!dashboard.is_overlay_enabled());
    dashboard.toggle_overlay(true);
    assert_eq!(
        dashboard.toggle_overlay(false),
        DashboardOverlayToggle::NoGameWindow
    );
    assert!(
        !dashboard.is_overlay_enabled(),
        "a lost game window turns it off"
    );
}
