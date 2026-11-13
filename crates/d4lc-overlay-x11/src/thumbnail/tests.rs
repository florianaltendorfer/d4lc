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

// X11 GetImage needs the requested rectangle on screen (BadMatch
// otherwise), unlike DWM, which reads the whole redirected window.

#[test]
fn the_readable_part_is_the_source_inside_the_screen() {
    let source = Rect {
        x: 0,
        y: 0,
        width: 200,
        height: 100,
    };
    // Game window at screen (1180, 100) on a 1280x720 screen: its first 100
    // columns are on screen.
    assert_eq!(
        onscreen_source_part(source, (1180, 100), (1280, 720)),
        Some(Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        })
    );
    // Window above-left of the screen: only the bottom-right part.
    assert_eq!(
        onscreen_source_part(source, (-150, -40), (1280, 720)),
        Some(Rect {
            x: 150,
            y: 40,
            width: 50,
            height: 60,
        })
    );
    // Fully on screen: unchanged.
    assert_eq!(
        onscreen_source_part(source, (10, 10), (1280, 720)),
        Some(source)
    );
    // Fully off screen: nothing readable.
    assert_eq!(onscreen_source_part(source, (1280, 0), (1280, 720)), None);
}

#[test]
fn an_unreadable_part_of_the_source_stays_black() {
    let source = Rect {
        x: 10,
        y: 20,
        width: 4,
        height: 2,
    };
    let part = Rect {
        x: 12,
        y: 20,
        width: 2,
        height: 2,
    };
    let part_pixels = frame(2, 2, |x, y| [1 + x as u8, 10 + y as u8, 100, 0]);
    let embedded = embed_source_part(&part_pixels, part, source);
    let expected = frame(4, 2, |x, y| {
        if x >= 2 {
            [1 + (x - 2) as u8, 10 + y as u8, 100, 0]
        } else {
            [0, 0, 0, 0]
        }
    });
    assert_eq!(embedded, expected);
}

// The backend retries a viewable game window whose read keeps failing and
// stops the thumbnails only once it stayed unreadable for the limit; a
// painted or paused refresh starts the count again. Upstream's DWM
// thumbnails never read pixels, so this is port behavior (see the module
// notes); the instants are synthetic.
#[test]
fn unreadable_game_window_stops_only_after_the_limit() {
    let limit = std::time::Duration::from_secs(3);
    let start = std::time::Instant::now();
    let at = |millis: u64| start + std::time::Duration::from_millis(millis);
    let unreadable = || RefreshOutcome::Unreadable("GetImage: Match error".to_string());

    let mut watch = UnreadableWatch::new(limit);
    assert_eq!(watch.observe(&RefreshOutcome::Painted, at(0)), None);
    assert_eq!(watch.observe(&unreadable(), at(100)), None, "first failure");
    assert_eq!(
        watch.observe(&unreadable(), at(3_099)),
        None,
        "below the limit"
    );
    assert_eq!(
        watch.observe(&unreadable(), at(3_100)),
        Some("the game window could not be read (GetImage: Match error)".to_string()),
        "stops at the limit with the read reason"
    );

    // A painted refresh resets the count.
    let mut watch = UnreadableWatch::new(limit);
    assert_eq!(watch.observe(&unreadable(), at(0)), None);
    assert_eq!(watch.observe(&RefreshOutcome::Painted, at(2_000)), None);
    assert_eq!(watch.observe(&unreadable(), at(2_500)), None);
    assert_eq!(
        watch.observe(&unreadable(), at(5_000)),
        None,
        "counted from 2.5 s"
    );
    assert!(watch.observe(&unreadable(), at(5_500)).is_some());

    // A paused refresh (game window not viewable) resets it as well.
    let mut watch = UnreadableWatch::new(limit);
    assert_eq!(watch.observe(&unreadable(), at(0)), None);
    assert_eq!(watch.observe(&RefreshOutcome::Paused, at(2_900)), None);
    assert_eq!(watch.observe(&unreadable(), at(3_000)), None);
    assert_eq!(watch.observe(&unreadable(), at(5_999)), None);
    assert!(watch.observe(&unreadable(), at(6_000)).is_some());
}
