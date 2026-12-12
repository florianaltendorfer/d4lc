//! Dashboard thumbnails: the Linux translation of upstream's DWM thumbnail
//! windows.
//!
//! Upstream (Diablo4Companion v5.5.0.0, `ThumbnailWindowViewModel.cs`,
//! `ThumbnailWindow.xaml(.cs)`, `DashboardViewModel.ToggleDashboardOverlayExecute`)
//! opens, for every enabled thumbnail, a borderless topmost window without a
//! taskbar entry at the destination rectangle and registers a DWM thumbnail
//! that shows `rcSource` of the game window (window-relative, the frame
//! included: `fSourceClientAreaOnly = false`) scaled to the window with
//! `opacity = (byte)Opacity`. d2c737ce converts the stored destination
//! (physical pixels) to WPF DIPs with the monitor DPI.
//!
//! Linux/X11 translation (`start_dashboard_thumbnails`, `real-x11`):
//! - one override-redirect ARGB window per thumbnail at the destination in
//!   screen pixels — X11 geometry is physical pixels, so no DPI conversion
//!   applies;
//! - the source rectangle is read from the game's client window every
//!   refresh (`GetImage`) and composed here: clipped to the window, scaled
//!   by area sampling, premultiplied with the opacity;
//! - the window is click-through (empty input shape), unlike upstream's
//!   WPF window, so a thumbnail never takes the game's input.
//!
//! Window states (upstream's DWM windows stay open until the overlay is
//! turned off): while the game window is not viewable (minimised, another
//! workspace) X11 cannot read it, so the thumbnails pause with their last
//! frame (kept by the backend and repainted on Expose, because the windows
//! have no backing store) and repaint from the game window once it is
//! viewable again; they stop on their own only
//! when the game window no longer exists, the X11 connection fails, or the
//! viewable window stays unreadable (`READ_FAILURE_LIMIT` in the backend).
//!
//! Limits recorded for the owner: X11 cannot read the parts of the game
//! window another window covers (DWM can) or the parts outside the screen
//! (`onscreen_source_part`; they show black), and the frame of a decorated
//! game window belongs to the window manager, so the source is relative to
//! the client area. Wayland has no window-relative capture or positioned
//! windows for a client; there the overlay reports that it needs X11.

use d4lc_core::Rect;
use std::time::{Duration, Instant};

/// One running thumbnail: name (window title), window-relative source,
/// destination in screen pixels and the DWM opacity byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardThumbnail {
    name: String,
    source: Rect,
    destination: Rect,
    opacity: u8,
}

impl DashboardThumbnail {
    pub fn new(name: &str, source: Rect, destination: Rect, opacity: u8) -> Self {
        Self {
            name: name.to_string(),
            source,
            destination,
            opacity,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn source(&self) -> Rect {
        self.source
    }

    pub fn opacity(&self) -> u8 {
        self.opacity
    }

    /// The thumbnail window's rectangle: the stored destination as is
    /// (screen pixels; see the module notes on d2c737ce).
    pub fn window_rect(&self) -> Rect {
        self.destination
    }
}

/// The part of `source` inside a game window of `window` (width, height);
/// `None` when nothing of it is inside.
pub fn clip_source_rect(source: Rect, window: (u32, u32)) -> Option<Rect> {
    let left = i64::from(source.x).max(0);
    let top = i64::from(source.y).max(0);
    let right = (i64::from(source.x) + i64::from(source.width)).min(i64::from(window.0));
    let bottom = (i64::from(source.y) + i64::from(source.height)).min(i64::from(window.1));
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect {
        x: i32::try_from(left).ok()?,
        y: i32::try_from(top).ok()?,
        width: u32::try_from(right - left).ok()?,
        height: u32::try_from(bottom - top).ok()?,
    })
}

/// The part of `source` (window-relative) that is on the screen, for a game
/// window whose top-left corner is at `window_origin` on a screen of
/// `screen` (width, height). X11 `GetImage` refuses (BadMatch) a rectangle
/// that is not fully on screen. `None` when nothing of it is on screen.
pub fn onscreen_source_part(
    source: Rect,
    window_origin: (i32, i32),
    screen: (u32, u32),
) -> Option<Rect> {
    let screen_in_window = Rect {
        x: window_origin.0.checked_neg()?,
        y: window_origin.1.checked_neg()?,
        width: screen.0,
        height: screen.1,
    };
    let left = i64::from(source.x).max(i64::from(screen_in_window.x));
    let top = i64::from(source.y).max(i64::from(screen_in_window.y));
    let right = (i64::from(source.x) + i64::from(source.width))
        .min(i64::from(screen_in_window.x) + i64::from(screen_in_window.width));
    let bottom = (i64::from(source.y) + i64::from(source.height))
        .min(i64::from(screen_in_window.y) + i64::from(screen_in_window.height));
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect {
        x: i32::try_from(left).ok()?,
        y: i32::try_from(top).ok()?,
        width: u32::try_from(right - left).ok()?,
        height: u32::try_from(bottom - top).ok()?,
    })
}

/// Place the packed 4-byte pixels of `part` (a rectangle inside `source`,
/// both window-relative) into a `source`-sized image; the rest is black.
pub fn embed_source_part(part_pixels: &[u8], part: Rect, source: Rect) -> Vec<u8> {
    let source_width = source.width as usize;
    let mut out = vec![0u8; source_width * source.height as usize * 4];
    let (Ok(dx), Ok(dy)) = (
        usize::try_from(i64::from(part.x) - i64::from(source.x)),
        usize::try_from(i64::from(part.y) - i64::from(source.y)),
    ) else {
        return out;
    };
    let part_width = part.width as usize;
    if dx + part_width > source_width || dy + part.height as usize > source.height as usize {
        return out;
    }
    for row in 0..part.height as usize {
        let from = row * part_width * 4;
        let Some(line) = part_pixels.get(from..from + part_width * 4) else {
            break;
        };
        let to = ((dy + row) * source_width + dx) * 4;
        out[to..to + part_width * 4].copy_from_slice(line);
    }
    out
}

/// Scale a BGRA/BGRX source image (`source_width` x `source_height`, rows
/// packed, 4 bytes per pixel, the fourth byte ignored) to
/// `width` x `height` premultiplied ARGB pixels with alpha `opacity`.
/// Every output pixel averages the source area it covers.
pub fn compose_thumbnail(
    source: &[u8],
    source_width: u32,
    source_height: u32,
    width: u32,
    height: u32,
    opacity: u8,
) -> Vec<u32> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let expected = (source_width as usize)
        .saturating_mul(source_height as usize)
        .saturating_mul(4);
    if pixel_count == 0 || source_width == 0 || source_height == 0 || source.len() < expected {
        return vec![0; pixel_count];
    }
    let columns = spans(source_width, width);
    let rows = spans(source_height, height);
    let alpha = f64::from(opacity) / 255.0;
    let mut out = Vec::with_capacity(pixel_count);
    for row in &rows {
        for column in &columns {
            let mut sum = [0.0f64; 3];
            let mut weight_sum = 0.0f64;
            for &(sy, wy) in row {
                for &(sx, wx) in column {
                    let weight = wx * wy;
                    let at = (sy as usize * source_width as usize + sx as usize) * 4;
                    sum[0] += f64::from(source[at]) * weight;
                    sum[1] += f64::from(source[at + 1]) * weight;
                    sum[2] += f64::from(source[at + 2]) * weight;
                    weight_sum += weight;
                }
            }
            let channel = |value: f64| -> u32 {
                let average = if weight_sum > 0.0 {
                    value / weight_sum
                } else {
                    0.0
                };
                (average * alpha).round().clamp(0.0, 255.0) as u32
            };
            let (blue, green, red) = (channel(sum[0]), channel(sum[1]), channel(sum[2]));
            out.push((u32::from(opacity) << 24) | (red << 16) | (green << 8) | blue);
        }
    }
    out
}

/// For every output index along one axis, the covered source indices with
/// their coverage weights.
fn spans(source: u32, target: u32) -> Vec<Vec<(u32, f64)>> {
    let scale = f64::from(source) / f64::from(target);
    (0..target)
        .map(|index| {
            let start = f64::from(index) * scale;
            let end = start + scale;
            let first = start.floor() as u32;
            let last = (end.ceil() as u32).min(source).max(first + 1);
            (first..last)
                .filter_map(|cell| {
                    let covered =
                        (end.min(f64::from(cell + 1)) - start.max(f64::from(cell))).max(0.0);
                    (covered > 0.0).then_some((cell.min(source - 1), covered))
                })
                .collect()
        })
        .collect()
}

/// What one refresh of the thumbnails did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// Every thumbnail was repainted from the game window.
    Painted,
    /// The game window exists but is not viewable; the thumbnails keep
    /// their last frame.
    Paused,
    /// The game window is viewable but could not be read (the reason).
    Unreadable(String),
}

/// When a viewable game window that keeps failing to read stops the
/// thumbnails: only after it stayed unreadable for `limit` without a
/// painted or paused refresh in between. Single read errors happen when the
/// window moves or resizes between the checks and the read.
#[derive(Debug, Clone)]
pub struct UnreadableWatch {
    limit: Duration,
    since: Option<Instant>,
}

impl UnreadableWatch {
    pub fn new(limit: Duration) -> Self {
        Self { limit, since: None }
    }

    /// Record one refresh at `now`; returns the stop reason once the game
    /// window stayed unreadable for the limit.
    pub fn observe(&mut self, outcome: &RefreshOutcome, now: Instant) -> Option<String> {
        match outcome {
            RefreshOutcome::Painted | RefreshOutcome::Paused => {
                self.since = None;
                None
            }
            RefreshOutcome::Unreadable(reason) => {
                let since = *self.since.get_or_insert(now);
                (now.saturating_duration_since(since) >= self.limit)
                    .then(|| format!("the game window could not be read ({reason})"))
            }
        }
    }
}

#[cfg(test)]
mod tests;
