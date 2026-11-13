//! X11 dashboard thumbnail windows (see `crate::thumbnail` for the upstream
//! mapping). One worker thread owns its own connection, the thumbnail
//! windows and the refresh loop; dropping the handle stops it and destroys
//! the windows.

use super::{find_argb_visual, try_set_always_on_top};
use crate::thumbnail::{clip_source_rect, compose_thumbnail, DashboardThumbnail};
use d4lc_core::Rect;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{ConnectionExt as ShapeConnectionExt, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ConnectionExt, CreateGCAux, CreateWindowAux, ImageFormat, ImageOrder,
    PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperConnectionExt;

/// Called once when the thumbnails stop on their own (game window gone,
/// X11 error); never for a stop the owner requested.
pub type ThumbnailStopCallback = Box<dyn FnOnce(String) + Send>;

/// The running thumbnails. Dropping it closes every thumbnail window.
pub struct DashboardThumbnails {
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    windows: Vec<u32>,
}

impl DashboardThumbnails {
    /// The X11 ids of the thumbnail windows, in thumbnail order.
    pub fn window_ids(&self) -> &[u32] {
        &self.windows
    }

    /// Whether the refresh loop still runs.
    pub fn is_running(&self) -> bool {
        !self.finished.load(Ordering::SeqCst)
    }
}

impl Drop for DashboardThumbnails {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct ThumbnailWindow {
    thumbnail: DashboardThumbnail,
    window: u32,
    gc: u32,
    depth: u8,
    width: u16,
    height: u16,
}

/// Open one thumbnail window per entry (destinations with an empty size
/// are skipped) and refresh them from `game_window` every `refresh`.
///
/// # Errors
///
/// Fails when no X11 display is reachable, the game window does not exist
/// or a window cannot be created; nothing stays open then.
pub fn start_dashboard_thumbnails(
    game_window: u32,
    thumbnails: Vec<DashboardThumbnail>,
    refresh: Duration,
    on_stop: ThumbnailStopCallback,
) -> Result<DashboardThumbnails, String> {
    let (conn, screen_num) =
        RustConnection::connect(None).map_err(|error| format!("X11 connect: {error}"))?;
    conn.get_geometry(game_window)
        .map_err(|error| format!("game window lookup: {error}"))?
        .reply()
        .map_err(|error| format!("the game window {game_window:#x} is not available: {error}"))?;
    let windows = create_windows(&conn, screen_num, thumbnails)?;
    let ids = windows.iter().map(|entry| entry.window).collect();
    let stop = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let worker = {
        let stop = Arc::clone(&stop);
        let finished = Arc::clone(&finished);
        std::thread::Builder::new()
            .name("d4lc-dashboard-thumbnails".to_string())
            .spawn(move || {
                let failure = refresh_loop(&conn, game_window, &windows, refresh, &stop);
                for entry in &windows {
                    let _ = conn.destroy_window(entry.window);
                }
                let _ = conn.flush();
                finished.store(true, Ordering::SeqCst);
                if let Some(reason) = failure {
                    on_stop(reason);
                }
            })
            .map_err(|error| format!("thumbnail thread: {error}"))?
    };
    Ok(DashboardThumbnails {
        stop,
        finished,
        worker: Some(worker),
        windows: ids,
    })
}

fn create_windows(
    conn: &RustConnection,
    screen_num: usize,
    thumbnails: Vec<DashboardThumbnail>,
) -> Result<Vec<ThumbnailWindow>, String> {
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let (visual, depth, argb) = find_argb_visual(conn, screen_num).unwrap_or((
        screen.root_visual,
        screen.root_depth,
        false,
    ));
    let mut aux = CreateWindowAux::new()
        .background_pixel(0)
        .border_pixel(0)
        .override_redirect(1u32);
    if argb {
        let colormap = conn
            .generate_id()
            .map_err(|error| format!("colormap id: {error}"))?;
        conn.create_colormap(
            x11rb::protocol::xproto::ColormapAlloc::NONE,
            colormap,
            root,
            visual,
        )
        .map_err(|error| format!("create_colormap: {error}"))?
        .check()
        .map_err(|error| format!("create_colormap check: {error}"))?;
        aux = aux.colormap(colormap);
    }
    let mut windows = Vec::new();
    for thumbnail in thumbnails {
        let rect = thumbnail.window_rect();
        let (Ok(width), Ok(height)) = (u16::try_from(rect.width), u16::try_from(rect.height))
        else {
            continue;
        };
        if width == 0 || height == 0 {
            continue;
        }
        let created = create_window(
            conn,
            root,
            depth,
            visual,
            &aux,
            rect,
            width,
            height,
            thumbnail.name(),
        );
        match created {
            Ok((window, gc)) => windows.push(ThumbnailWindow {
                thumbnail,
                window,
                gc,
                depth,
                width,
                height,
            }),
            Err(error) => {
                for entry in &windows {
                    let _ = conn.destroy_window(entry.window);
                }
                let _ = conn.flush();
                return Err(error);
            }
        }
    }
    conn.flush().map_err(|error| format!("flush: {error}"))?;
    Ok(windows)
}

#[allow(clippy::too_many_arguments)]
fn create_window(
    conn: &RustConnection,
    root: u32,
    depth: u8,
    visual: u32,
    aux: &CreateWindowAux,
    rect: Rect,
    width: u16,
    height: u16,
    name: &str,
) -> Result<(u32, u32), String> {
    let window = conn
        .generate_id()
        .map_err(|error| format!("window id: {error}"))?;
    let x = rect.x.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    let y = rect.y.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    conn.create_window(
        depth,
        window,
        root,
        x,
        y,
        width,
        height,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
        aux,
    )
    .map_err(|error| format!("create thumbnail window: {error}"))?
    .check()
    .map_err(|error| format!("create thumbnail window check: {error}"))?;
    // Upstream sets the window Title to the thumbnail name.
    let title = format!("d4lc dashboard: {name}");
    let _ = WrapperConnectionExt::change_property8(
        conn,
        PropMode::REPLACE,
        window,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        title.as_bytes(),
    );
    // Topmost (upstream Topmost="True"); override-redirect keeps it off the
    // taskbar (ShowInTaskbar="False").
    let _ = try_set_always_on_top(conn, window, root);
    // Click-through: an empty input shape.
    if let Ok(cookie) = conn.shape_rectangles(
        SO::SET,
        SK::INPUT,
        ClipOrdering::UNSORTED,
        window,
        0,
        0,
        &[],
    ) {
        let _ = cookie.check();
    }
    conn.map_window(window)
        .map_err(|error| format!("map thumbnail window: {error}"))?
        .check()
        .map_err(|error| format!("map thumbnail window check: {error}"))?;
    let gc = conn
        .generate_id()
        .map_err(|error| format!("gc id: {error}"))?;
    conn.create_gc(gc, window, &CreateGCAux::new())
        .map_err(|error| format!("create_gc: {error}"))?
        .check()
        .map_err(|error| format!("create_gc check: {error}"))?;
    Ok((window, gc))
}

/// Refresh until a stop is requested; returns the reason of a stop on its
/// own.
fn refresh_loop(
    conn: &RustConnection,
    game_window: u32,
    windows: &[ThumbnailWindow],
    refresh: Duration,
    stop: &AtomicBool,
) -> Option<String> {
    while !stop.load(Ordering::SeqCst) {
        let geometry = match conn.get_geometry(game_window).map(|cookie| cookie.reply()) {
            Ok(Ok(geometry)) => geometry,
            Ok(Err(error)) => return Some(format!("the game window closed ({error})")),
            Err(error) => return Some(format!("the X11 connection failed: {error}")),
        };
        let window_size = (u32::from(geometry.width), u32::from(geometry.height));
        for entry in windows {
            if let Err(error) = refresh_one(conn, game_window, window_size, entry) {
                if stop.load(Ordering::SeqCst) {
                    return None;
                }
                return Some(error);
            }
        }
        if let Err(error) = conn.flush() {
            return Some(format!("the X11 connection failed: {error}"));
        }
        std::thread::sleep(refresh);
    }
    None
}

fn refresh_one(
    conn: &RustConnection,
    game_window: u32,
    window_size: (u32, u32),
    entry: &ThumbnailWindow,
) -> Result<(), String> {
    let width = u32::from(entry.width);
    let height = u32::from(entry.height);
    let pixels = match clip_source_rect(entry.thumbnail.source(), window_size) {
        Some(source) => {
            let image = read_source(conn, game_window, source)?;
            compose_thumbnail(
                &image,
                source.width,
                source.height,
                width,
                height,
                entry.thumbnail.opacity(),
            )
        }
        // Nothing of the source is inside the game window: transparent.
        None => vec![0; (width as usize) * (height as usize)],
    };
    put_pixels(conn, entry, &pixels)
}

/// The source rectangle as packed 4-byte BGRX pixels.
fn read_source(conn: &RustConnection, game_window: u32, source: Rect) -> Result<Vec<u8>, String> {
    let (Ok(x), Ok(y), Ok(width), Ok(height)) = (
        i16::try_from(source.x),
        i16::try_from(source.y),
        u16::try_from(source.width),
        u16::try_from(source.height),
    ) else {
        return Err(format!(
            "the source rectangle {source:?} is outside the X11 range"
        ));
    };
    let reply = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            game_window,
            x,
            y,
            width,
            height,
            u32::MAX,
        )
        .map_err(|error| format!("the X11 connection failed: {error}"))?
        .reply()
        .map_err(|error| format!("the game window closed ({error})"))?;
    let pixels = usize::from(width) * usize::from(height);
    let lsb_first = conn.setup().image_byte_order == ImageOrder::LSB_FIRST;
    if reply.data.len() != pixels * 4 || !(reply.depth == 24 || reply.depth == 32) || !lsb_first {
        return Err(format!(
            "unsupported game window pixel format (depth {}, {} bytes for {}x{})",
            reply.depth,
            reply.data.len(),
            width,
            height
        ));
    }
    Ok(reply.data)
}

/// Write the premultiplied ARGB pixels, split into requests the server
/// accepts.
fn put_pixels(
    conn: &RustConnection,
    entry: &ThumbnailWindow,
    pixels: &[u32],
) -> Result<(), String> {
    let row_bytes = usize::from(entry.width) * 4;
    let max_bytes = conn
        .maximum_request_bytes()
        .saturating_sub(64)
        .max(row_bytes);
    let rows_per_request = (max_bytes / row_bytes).clamp(1, usize::from(entry.height));
    let mut row = 0usize;
    while row < usize::from(entry.height) {
        let rows = rows_per_request.min(usize::from(entry.height) - row);
        let start = row * usize::from(entry.width);
        let end = start + rows * usize::from(entry.width);
        let data: Vec<u8> = pixels[start..end]
            .iter()
            .flat_map(|pixel| pixel.to_le_bytes())
            .collect();
        // 32 bits per pixel either way; a depth-24 fallback window (no ARGB
        // visual) ignores the alpha byte.
        let depth = entry.depth;
        conn.put_image(
            ImageFormat::Z_PIXMAP,
            entry.window,
            entry.gc,
            entry.width,
            u16::try_from(rows).unwrap_or(u16::MAX),
            0,
            i16::try_from(row).unwrap_or(i16::MAX),
            0,
            depth,
            &data,
        )
        .map_err(|error| format!("the X11 connection failed: {error}"))?;
        row += rows;
    }
    Ok(())
}
