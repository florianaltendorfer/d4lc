//! Dashboard ViewModel — the thumbnail editor's pure state.
//!
//! Upstream reference (Diablo4Companion v5.5.0.0, unchanged at master
//! a52216f5): `D4Companion/ViewModels/DashboardViewModel.cs`,
//! `ViewModels/Entities/ThumbnailPersistentVM.cs` and
//! `Views/DashboardView.xaml(.cs)`.
//!
//! A thumbnail shows a *source* rectangle of the game window at a
//! *destination* rectangle on the screen. The editor lists the thumbnails,
//! adds and deletes them (deletion asks first), edits both rectangles with
//! numeric fields or with the mouse on a screenshot of the game window, and
//! keeps the destination at the source's aspect ratio.
//!
//! ## Boundary rules
//!
//! - No Slint handles, no file I/O, no capture or overlay handles. Every
//!   command returns whether it changed the thumbnails; the app saves
//!   `Config/Dashboard.json` (`d4lc_config::save_dashboard_thumbnails`)
//!   after each change, like upstream's `SaveThumbnails` calls.
//!
//! ## Recorded deviations
//!
//! - Upstream's numeric boxes clamp typed values to their ranges
//!   ([`ThumbnailField::range`]); values derived from the aspect ratio are
//!   stored as computed, as upstream's view-model stores them.
//! - The overlay toggle without a game window also stops thumbnails that
//!   are still shown (upstream only clears the flag and leaves its DWM
//!   windows open without a source).

pub use d4lc_config::ThumbnailPersistent;

/// One numeric field of the selected thumbnail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbnailField {
    SourceX,
    SourceY,
    SourceWidth,
    SourceHeight,
    DestinationX,
    DestinationY,
    DestinationWidth,
    DestinationHeight,
    Opacity,
}

impl ThumbnailField {
    /// The `NumericUpDown` `Minimum`/`Maximum` of the field
    /// (DashboardView.xaml): positions 0-9999, sizes 5-9999, alpha 0-255.
    pub const fn range(self) -> (i32, i32) {
        match self {
            Self::SourceX | Self::SourceY | Self::DestinationX | Self::DestinationY => (0, 9999),
            Self::SourceWidth
            | Self::SourceHeight
            | Self::DestinationWidth
            | Self::DestinationHeight => (5, 9999),
            Self::Opacity => (0, 255),
        }
    }

    /// The field's current value on `thumbnail`.
    pub fn value(self, thumbnail: &ThumbnailPersistent) -> i32 {
        match self {
            Self::SourceX => thumbnail.source_position_x,
            Self::SourceY => thumbnail.source_position_y,
            Self::SourceWidth => thumbnail.source_width,
            Self::SourceHeight => thumbnail.source_height,
            Self::DestinationX => thumbnail.destination_position_x,
            Self::DestinationY => thumbnail.destination_position_y,
            Self::DestinationWidth => thumbnail.destination_width,
            Self::DestinationHeight => thumbnail.destination_height,
            Self::Opacity => thumbnail.opacity,
        }
    }
}

/// A pixel of the screenshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DashboardPixel {
    pub x: i32,
    pub y: i32,
}

/// The screenshot's size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DashboardImageSize {
    pub width: i32,
    pub height: i32,
}

/// Outline colors of the screenshot overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashboardRoiColor {
    /// Other thumbnails (both rectangles) while "Show all" is on.
    Blue,
    /// The selected thumbnail's destination.
    Green,
    /// The selected thumbnail's source.
    Red,
}

impl DashboardRoiColor {
    /// Every outline is drawn with `StrokeThickness` 4.
    pub const fn stroke_width(self) -> u32 {
        4
    }
}

/// One rectangle outline drawn over the screenshot, in screenshot pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DashboardRoiOutline {
    pub color: DashboardRoiColor,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Result of the overlay power button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DashboardOverlayToggle {
    /// No game window: the overlay is off (and any shown thumbnail must go).
    NoGameWindow,
    /// The overlay turned on with these enabled thumbnails.
    Started(Vec<ThumbnailPersistent>),
    /// The overlay turned off; every thumbnail closes.
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DragStart {
    pixel: DashboardPixel,
    roi_x: i32,
    roi_y: i32,
}

/// The dashboard editor state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardViewModel {
    thumbnails: Vec<ThumbnailPersistent>,
    selected: Option<String>,
    thumbnail_name: String,
    overlay_enabled: bool,
    source_roi_active: bool,
    show_all_rois: bool,
    pending_delete: Option<String>,
    drag: Option<DragStart>,
}

impl DashboardViewModel {
    /// `InitThumbnails`: the loaded (sorted) list, the first one selected.
    pub fn new(mut thumbnails: Vec<ThumbnailPersistent>) -> Self {
        d4lc_config::sort_dashboard_thumbnails(&mut thumbnails);
        let selected = thumbnails.first().map(|first| first.name.clone());
        Self {
            thumbnails,
            selected,
            thumbnail_name: String::new(),
            overlay_enabled: false,
            source_roi_active: true,
            show_all_rois: false,
            pending_delete: None,
            drag: None,
        }
    }

    pub fn thumbnails(&self) -> &[ThumbnailPersistent] {
        &self.thumbnails
    }

    /// The list in the form `save_dashboard_thumbnails` takes.
    pub fn thumbnails_mut_for_save(&mut self) -> &mut [ThumbnailPersistent] {
        &mut self.thumbnails
    }

    pub fn selected_name(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn selected_thumbnail(&self) -> Option<&ThumbnailPersistent> {
        let name = self.selected.as_deref()?;
        self.thumbnails.iter().find(|item| item.name == name)
    }

    fn selected_thumbnail_mut(&mut self) -> Option<&mut ThumbnailPersistent> {
        let name = self.selected.as_deref()?;
        self.thumbnails.iter_mut().find(|item| item.name == name)
    }

    pub fn thumbnail_name(&self) -> &str {
        &self.thumbnail_name
    }

    pub fn set_thumbnail_name(&mut self, name: &str) {
        self.thumbnail_name = name.to_string();
    }

    pub fn is_overlay_enabled(&self) -> bool {
        self.overlay_enabled
    }

    pub fn is_source_roi_active(&self) -> bool {
        self.source_roi_active
    }

    pub fn is_destination_roi_active(&self) -> bool {
        !self.source_roi_active
    }

    pub fn is_show_all_rois_active(&self) -> bool {
        self.show_all_rois
    }

    pub fn pending_delete(&self) -> Option<&str> {
        self.pending_delete.as_deref()
    }

    /// The editor controls (list, name box, toggles, fields) are enabled
    /// only while the overlay is off.
    pub fn is_editing_enabled(&self) -> bool {
        !self.overlay_enabled
    }

    /// The numeric fields additionally need a selection
    /// (`MultiAndBooleanConverter` of !overlay and `IsSelectedThumbnailSet`).
    pub fn are_fields_enabled(&self) -> bool {
        self.is_editing_enabled() && self.selected_thumbnail().is_some()
    }

    /// `CanAddThumbnailExecute`.
    pub fn can_add_thumbnail(&self) -> bool {
        !self.thumbnail_name.is_empty()
            && !self
                .thumbnails
                .iter()
                .any(|item| item.name == self.thumbnail_name)
            && !self.overlay_enabled
    }

    /// `AddThumbnailExecute`: a default thumbnail with the typed name, sorted
    /// in; the selection is kept. Returns whether the list changed.
    pub fn add_thumbnail(&mut self) -> bool {
        if !self.can_add_thumbnail() {
            return false;
        }
        self.thumbnails.push(ThumbnailPersistent {
            name: self.thumbnail_name.clone(),
            ..ThumbnailPersistent::default()
        });
        d4lc_config::sort_dashboard_thumbnails(&mut self.thumbnails);
        self.update_selection();
        true
    }

    /// `SetSelectedThumbnailEditExecute` (left click on a list entry).
    pub fn select(&mut self, name: &str) -> bool {
        if !self.is_editing_enabled() || !self.thumbnails.iter().any(|item| item.name == name) {
            return false;
        }
        self.selected = Some(name.to_string());
        self.drag = None;
        true
    }

    /// `SetSelectedThumbnailEditToggleExecute` (right click): flip
    /// `IsEnabled`. Returns whether the list changed.
    pub fn toggle_enabled(&mut self, name: &str) -> bool {
        if !self.is_editing_enabled() {
            return false;
        }
        let Some(item) = self.thumbnails.iter_mut().find(|item| item.name == name) else {
            return false;
        };
        item.is_enabled = !item.is_enabled;
        true
    }

    /// `RemoveThumbnailExecute`: ask before deleting.
    pub fn request_delete(&mut self, name: &str) -> bool {
        if !self.is_editing_enabled() || !self.thumbnails.iter().any(|item| item.name == name) {
            return false;
        }
        self.pending_delete = Some(name.to_string());
        true
    }

    /// The negative answer of the confirmation.
    pub fn cancel_delete(&mut self) {
        self.pending_delete = None;
    }

    /// The affirmative answer: remove the thumbnail, then `UpdateThumbnails`.
    /// Returns whether the list changed.
    pub fn confirm_delete(&mut self) -> bool {
        let Some(name) = self.pending_delete.take() else {
            return false;
        };
        let before = self.thumbnails.len();
        self.thumbnails.retain(|item| item.name != name);
        self.update_selection();
        self.thumbnails.len() != before
    }

    /// `UpdateThumbnails`: keep the selected name when it still exists,
    /// else select the first thumbnail (or none).
    fn update_selection(&mut self) {
        let keep = self
            .selected
            .as_deref()
            .is_some_and(|name| self.thumbnails.iter().any(|item| item.name == name));
        if !keep {
            self.selected = self.thumbnails.first().map(|first| first.name.clone());
            self.drag = None;
        }
    }

    /// `IsSourceROIActive` setter (the destination toggle is its inverse).
    pub fn set_source_roi_active(&mut self, active: bool) -> bool {
        if !self.is_editing_enabled() {
            return false;
        }
        self.source_roi_active = active;
        self.drag = None;
        true
    }

    /// `IsDestinationROIActive` setter.
    pub fn set_destination_roi_active(&mut self, active: bool) -> bool {
        self.set_source_roi_active(!active)
    }

    /// `IsShowAllROIsActive` setter.
    pub fn set_show_all_rois(&mut self, active: bool) -> bool {
        if !self.is_editing_enabled() {
            return false;
        }
        self.show_all_rois = active;
        true
    }

    /// A numeric field edit of the selected thumbnail, clamped to the
    /// field's range, with the `ThumbnailPersistentVM` aspect-ratio
    /// derivations. Returns whether the thumbnail changed (save it).
    pub fn set_field(&mut self, field: ThumbnailField, value: i32) -> bool {
        if !self.is_editing_enabled() {
            return false;
        }
        let (min, max) = field.range();
        let value = value.clamp(min, max);
        let Some(thumbnail) = self.selected_thumbnail_mut() else {
            return false;
        };
        apply_field(thumbnail, field, value);
        true
    }

    fn active_roi(&self) -> Option<(i32, i32, i32, i32)> {
        let thumbnail = self.selected_thumbnail()?;
        Some(if self.source_roi_active {
            (
                thumbnail.source_position_x,
                thumbnail.source_position_y,
                thumbnail.source_width,
                thumbnail.source_height,
            )
        } else {
            (
                thumbnail.destination_position_x,
                thumbnail.destination_position_y,
                thumbnail.destination_width,
                thumbnail.destination_height,
            )
        })
    }

    fn set_active_roi_position(&mut self, x: i32, y: i32) -> bool {
        let source = self.source_roi_active;
        let Some(thumbnail) = self.selected_thumbnail_mut() else {
            return false;
        };
        if source {
            thumbnail.source_position_x = x;
            thumbnail.source_position_y = y;
        } else {
            thumbnail.destination_position_x = x;
            thumbnail.destination_position_y = y;
        }
        true
    }

    /// Left button down (single click) on the screenshot: start dragging
    /// the active rectangle.
    pub fn begin_drag(&mut self, pixel: DashboardPixel) -> bool {
        if !self.is_editing_enabled() {
            return false;
        }
        let Some((roi_x, roi_y, _, _)) = self.active_roi() else {
            return false;
        };
        self.drag = Some(DragStart {
            pixel,
            roi_x,
            roi_y,
        });
        true
    }

    /// Mouse move while dragging: move the active rectangle by the pixel
    /// delta, kept inside the image. Returns whether it moved (save it).
    pub fn drag_to(&mut self, pixel: DashboardPixel, image: DashboardImageSize) -> bool {
        let Some(start) = self.drag else {
            return false;
        };
        let Some((_, _, width, height)) = self.active_roi() else {
            self.drag = None;
            return false;
        };
        let max_x = (image.width - width).max(0);
        let max_y = (image.height - height).max(0);
        let x = (start.roi_x + (pixel.x - start.pixel.x)).clamp(0, max_x);
        let y = (start.roi_y + (pixel.y - start.pixel.y)).clamp(0, max_y);
        self.set_active_roi_position(x, y)
    }

    /// Left button up (or the button no longer pressed).
    pub fn end_drag(&mut self) {
        self.drag = None;
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// A double click on the screenshot puts the active rectangle's
    /// position at the pixel.
    pub fn double_click(&mut self, pixel: DashboardPixel) -> bool {
        if !self.is_editing_enabled() {
            return false;
        }
        self.drag = None;
        self.set_active_roi_position(pixel.x, pixel.y)
    }

    /// The outlines over the screenshot, bottom to top: the other
    /// thumbnails in blue while "Show all" is on (`DrawROIsOnBitmap`), then
    /// the selected destination (green) and source (red).
    pub fn roi_outlines(&self) -> Vec<DashboardRoiOutline> {
        let Some(selected) = self.selected_thumbnail() else {
            return Vec::new();
        };
        let mut outlines = Vec::new();
        if self.show_all_rois {
            for other in self
                .thumbnails
                .iter()
                .filter(|item| item.name != selected.name)
            {
                outlines.push(destination_outline(other, DashboardRoiColor::Blue));
                outlines.push(source_outline(other, DashboardRoiColor::Blue));
            }
        }
        outlines.push(destination_outline(selected, DashboardRoiColor::Green));
        outlines.push(source_outline(selected, DashboardRoiColor::Red));
        outlines
    }

    /// `ToggleDashboardOverlayExecute`. `game_window_found` is the result of
    /// looking for the Diablo IV window.
    pub fn toggle_overlay(&mut self, game_window_found: bool) -> DashboardOverlayToggle {
        if !game_window_found {
            self.overlay_enabled = false;
            return DashboardOverlayToggle::NoGameWindow;
        }
        self.overlay_enabled = !self.overlay_enabled;
        self.drag = None;
        if self.overlay_enabled {
            DashboardOverlayToggle::Started(
                self.thumbnails
                    .iter()
                    .filter(|item| item.is_enabled)
                    .cloned()
                    .collect(),
            )
        } else {
            DashboardOverlayToggle::Stopped
        }
    }

    /// Turn the overlay flag off without a toggle (the thumbnails stopped on
    /// their own, e.g. the game window closed).
    pub fn overlay_stopped(&mut self) {
        self.overlay_enabled = false;
    }
}

fn destination_outline(
    thumbnail: &ThumbnailPersistent,
    color: DashboardRoiColor,
) -> DashboardRoiOutline {
    DashboardRoiOutline {
        color,
        x: thumbnail.destination_position_x,
        y: thumbnail.destination_position_y,
        width: thumbnail.destination_width,
        height: thumbnail.destination_height,
    }
}

fn source_outline(
    thumbnail: &ThumbnailPersistent,
    color: DashboardRoiColor,
) -> DashboardRoiOutline {
    DashboardRoiOutline {
        color,
        x: thumbnail.source_position_x,
        y: thumbnail.source_position_y,
        width: thumbnail.source_width,
        height: thumbnail.source_height,
    }
}

/// `(int)Math.Round((double)value * numerator / denominator)`;
/// `Math.Round(double)` rounds half to even.
fn scaled(value: i32, numerator: i32, denominator: i32) -> i32 {
    let exact = f64::from(value) * f64::from(numerator) / f64::from(denominator);
    // Saturating float-to-int conversion; the fields stay far below i32.
    exact.round_ties_even() as i32
}

fn apply_field(thumbnail: &mut ThumbnailPersistent, field: ThumbnailField, value: i32) {
    let has_source_size = thumbnail.source_width > 0 && thumbnail.source_height > 0;
    match field {
        ThumbnailField::SourceX => thumbnail.source_position_x = value,
        ThumbnailField::SourceY => thumbnail.source_position_y = value,
        ThumbnailField::DestinationX => thumbnail.destination_position_x = value,
        ThumbnailField::DestinationY => thumbnail.destination_position_y = value,
        ThumbnailField::Opacity => thumbnail.opacity = value,
        ThumbnailField::DestinationWidth => {
            thumbnail.destination_width = value;
            if has_source_size {
                thumbnail.destination_height =
                    scaled(value, thumbnail.source_height, thumbnail.source_width);
            }
        }
        ThumbnailField::DestinationHeight => {
            thumbnail.destination_height = value;
            if has_source_size {
                thumbnail.destination_width =
                    scaled(value, thumbnail.source_width, thumbnail.source_height);
            }
        }
        ThumbnailField::SourceWidth | ThumbnailField::SourceHeight => {
            if field == ThumbnailField::SourceWidth {
                thumbnail.source_width = value;
            } else {
                thumbnail.source_height = value;
            }
            // UpdateDestinationHeight: keep the destination width.
            if thumbnail.source_width > 0 && thumbnail.source_height > 0 {
                thumbnail.destination_height = scaled(
                    thumbnail.destination_width,
                    thumbnail.source_height,
                    thumbnail.source_width,
                );
            }
        }
    }
}

/// `TryGetPixelPosition`: map a position on the displayed screenshot to an
/// image pixel. `None` when nothing is displayed.
pub fn dashboard_pixel_position(
    position: (f64, f64),
    displayed: (f64, f64),
    image: DashboardImageSize,
) -> Option<DashboardPixel> {
    if displayed.0 <= 0.0 || displayed.1 <= 0.0 || image.width <= 0 || image.height <= 0 {
        return None;
    }
    let scale_x = f64::from(image.width) / displayed.0;
    let scale_y = f64::from(image.height) / displayed.1;
    // C# `(int)` truncates toward zero.
    let x = (position.0 * scale_x).trunc() as i32;
    let y = (position.1 * scale_y).trunc() as i32;
    Some(DashboardPixel {
        x: x.clamp(0, image.width - 1),
        y: y.clamp(0, image.height - 1),
    })
}

#[cfg(test)]
mod tests;
