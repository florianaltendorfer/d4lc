use super::*;

// Expectations follow upstream ThumbnailWindowViewModel.cs /
// ThumbnailWindow.xaml.cs (v5.5.0.0, d2c737ce DPI fix): the DWM thumbnail
// shows rcSource of the game window scaled to the destination window with
// `opacity = (byte)Opacity`. Frames here are synthetic.

/// A BGRA frame (4 bytes per pixel, rows packed) from a pixel function.
fn frame(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for y in 0..height {
        for x in 0..width {
            bytes.extend_from_slice(&pixel(x, y));
        }
    }
    bytes
}

#[test]
fn the_source_rect_is_clipped_to_the_game_window() {
    let window = (100, 80);
    assert_eq!(
        clip_source_rect(
            Rect {
                x: 10,
                y: 20,
                width: 30,
                height: 40
            },
            window
        ),
        Some(Rect {
            x: 10,
            y: 20,
            width: 30,
            height: 40
        })
    );
    assert_eq!(
        clip_source_rect(
            Rect {
                x: 90,
                y: 70,
                width: 30,
                height: 40
            },
            window
        ),
        Some(Rect {
            x: 90,
            y: 70,
            width: 10,
            height: 10
        })
    );
    assert_eq!(
        clip_source_rect(
            Rect {
                x: -5,
                y: 0,
                width: 10,
                height: 10
            },
            window
        ),
        Some(Rect {
            x: 0,
            y: 0,
            width: 5,
            height: 10
        })
    );
    assert_eq!(
        clip_source_rect(
            Rect {
                x: 100,
                y: 0,
                width: 10,
                height: 10
            },
            window
        ),
        None
    );
    assert_eq!(
        clip_source_rect(
            Rect {
                x: 0,
                y: 0,
                width: 0,
                height: 10
            },
            window
        ),
        None
    );
}

#[test]
fn an_identity_thumbnail_keeps_the_pixels_at_full_opacity() {
    // BGRA (blue 10, green 20, red 30) -> ARGB 0xFF1E140A.
    let source = frame(2, 1, |x, _| {
        if x == 0 {
            [10, 20, 30, 0]
        } else {
            [0, 0, 255, 0]
        }
    });
    let pixels = compose_thumbnail(&source, 2, 1, 2, 1, 255);
    assert_eq!(pixels, vec![0xFF1E_140A, 0xFFFF_0000]);
}

#[test]
fn opacity_premultiplies_every_channel() {
    // DWM opacity 128 over a white pixel: alpha 128, colour 255*128/255.
    let source = frame(1, 1, |_, _| [255, 255, 255, 255]);
    assert_eq!(
        compose_thumbnail(&source, 1, 1, 1, 1, 128),
        vec![0x8080_8080]
    );
    assert_eq!(compose_thumbnail(&source, 1, 1, 1, 1, 0), vec![0]);
}

#[test]
fn scaling_up_and_down_samples_the_source() {
    // A 2x2 checker scaled to 4x4: each source pixel covers a 2x2 block.
    let source = frame(2, 2, |x, y| {
        if (x + y) % 2 == 0 {
            [0, 0, 0, 0]
        } else {
            [255, 255, 255, 0]
        }
    });
    let up = compose_thumbnail(&source, 2, 2, 4, 4, 255);
    assert_eq!(up.len(), 16);
    assert_eq!(up[0], 0xFF00_0000, "top-left block is black");
    assert_eq!(up[3], 0xFFFF_FFFF, "top-right block is white");
    assert_eq!(up[12], 0xFFFF_FFFF, "bottom-left block is white");
    assert_eq!(up[15], 0xFF00_0000, "bottom-right block is black");
    // 4x2 -> 2x1: every output pixel averages its 2x2 source area.
    let source = frame(4, 2, |x, _| {
        if x < 2 {
            [0, 0, 200, 0]
        } else {
            [0, 100, 0, 0]
        }
    });
    assert_eq!(
        compose_thumbnail(&source, 4, 2, 2, 1, 255),
        vec![0xFFC8_0000, 0xFF00_6400]
    );
}

#[test]
fn destination_values_are_screen_pixels_without_dpi_conversion() {
    // d2c737ce converts the stored physical pixels to WPF DIPs with the
    // monitor DPI; X11 window geometry is physical pixels already, so the
    // stored destination is the window rectangle as is.
    let thumbnail = DashboardThumbnail::new(
        "Minimap",
        Rect {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        },
        Rect {
            x: 1700,
            y: 40,
            width: 200,
            height: 100,
        },
        255,
    );
    assert_eq!(
        thumbnail.window_rect(),
        Rect {
            x: 1700,
            y: 40,
            width: 200,
            height: 100
        }
    );
    assert_eq!(thumbnail.name(), "Minimap");
    assert_eq!(
        thumbnail.source(),
        Rect {
            x: 1,
            y: 2,
            width: 3,
            height: 4
        }
    );
    assert_eq!(thumbnail.opacity(), 255);
}
