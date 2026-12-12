//! The dashboard thumbnail list (`Config/Dashboard.json`).
//!
//! Upstream reference (Diablo4Companion v5.5.0.0, unchanged at master
//! a52216f5): `D4Companion.Entities/ThumbnailPersistent.cs` and
//! `D4Companion.Services/DashboardManager.cs`. The file is a top-level JSON
//! array of `ThumbnailPersistent`; `LoadThumbnails` reads it, sorts it by
//! name with `StringComparison.Ordinal` and writes it back, and
//! `SaveThumbnails` sorts before every indented write.
//!
//! Recorded deviations: an unreadable file is reported and left untouched
//! (upstream throws from the manager's constructor), and fields are read
//! with the lenient rules of the other config files (a mistyped field keeps
//! its default, an integer may be a numeric string).

use crate::{json, persistence};
use std::cmp::Ordering;
use std::fs;
use std::path::Path;

/// Upstream `DashboardManager.LoadThumbnails` / `SaveThumbnails` both use
/// this exact name.
pub const DASHBOARD_PATH: &str = "Config/Dashboard.json";

/// One dashboard thumbnail: a source rectangle of the game window shown at
/// a destination rectangle on the screen. Field order and defaults follow
/// the upstream entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThumbnailPersistent {
    pub name: String,
    pub is_enabled: bool,
    pub destination_position_x: i32,
    pub destination_position_y: i32,
    pub destination_width: i32,
    pub destination_height: i32,
    pub source_position_x: i32,
    pub source_position_y: i32,
    pub source_width: i32,
    pub source_height: i32,
    pub opacity: i32,
}

impl Default for ThumbnailPersistent {
    fn default() -> Self {
        Self {
            name: String::new(),
            is_enabled: true,
            destination_position_x: 0,
            destination_position_y: 0,
            destination_width: 50,
            destination_height: 50,
            source_position_x: 0,
            source_position_y: 0,
            source_width: 50,
            source_height: 50,
            opacity: 255,
        }
    }
}

/// Sort like upstream's `string.Compare(x.Name, y.Name,
/// StringComparison.Ordinal)`: by UTF-16 code units, not by code points.
pub fn sort_dashboard_thumbnails(thumbnails: &mut [ThumbnailPersistent]) {
    thumbnails.sort_by(|left, right| ordinal_utf16(&left.name, &right.name));
}

fn ordinal_utf16(left: &str, right: &str) -> Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

/// Load the thumbnails the way upstream does when the app starts
/// (`DashboardManager.LoadThumbnails`): read, sort and write the sorted list
/// back. A missing file yields the empty list and creates the file.
///
/// # Errors
///
/// Returns the read, parse or write error; an unreadable file is never
/// replaced.
pub fn load_dashboard_thumbnails_and_save(root: &Path) -> Result<Vec<ThumbnailPersistent>, String> {
    let mut thumbnails = load_dashboard_thumbnails(root)?;
    save_dashboard_thumbnails(root, &mut thumbnails)?;
    Ok(thumbnails)
}

fn load_dashboard_thumbnails(root: &Path) -> Result<Vec<ThumbnailPersistent>, String> {
    let path = root.join(DASHBOARD_PATH);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("failed to read {}: {error}", path.display()))?;
    let items = json::parse_array(&text, DASHBOARD_PATH)?;
    items
        .iter()
        .filter_map(|item| json::Fields::of(item, DASHBOARD_PATH))
        .map(parse_thumbnail)
        .collect()
}

fn parse_thumbnail(fields: json::Fields<'_>) -> Result<ThumbnailPersistent, String> {
    let defaults = ThumbnailPersistent::default();
    let int = |key: &str, default: i32| -> Result<i32, String> {
        Ok(fields.i32(key)?.unwrap_or(default))
    };
    Ok(ThumbnailPersistent {
        name: fields.string("Name").unwrap_or_default(),
        is_enabled: fields.bool("IsEnabled").unwrap_or(defaults.is_enabled),
        destination_position_x: int("DestinationPositionX", defaults.destination_position_x)?,
        destination_position_y: int("DestinationPositionY", defaults.destination_position_y)?,
        destination_width: int("DestinationWidth", defaults.destination_width)?,
        destination_height: int("DestinationHeight", defaults.destination_height)?,
        source_position_x: int("SourcePositionX", defaults.source_position_x)?,
        source_position_y: int("SourcePositionY", defaults.source_position_y)?,
        source_width: int("SourceWidth", defaults.source_width)?,
        source_height: int("SourceHeight", defaults.source_height)?,
        opacity: int("Opacity", defaults.opacity)?,
    })
}

/// Persist the thumbnails (`DashboardManager.SaveThumbnails`): sort the list
/// in place, then write the indented upstream-shaped array atomically.
///
/// # Errors
///
/// Returns the write error; the previous file stays in place then.
pub fn save_dashboard_thumbnails(
    root: &Path,
    thumbnails: &mut [ThumbnailPersistent],
) -> Result<(), String> {
    sort_dashboard_thumbnails(thumbnails);
    let objects: Vec<json::Object> = thumbnails.iter().map(thumbnail_object).collect();
    persistence::write_atomic(root, DASHBOARD_PATH, &json::to_file_text(&objects))
        .map(|_| ())
        .map_err(String::from)
}

fn thumbnail_object(thumbnail: &ThumbnailPersistent) -> json::Object {
    json::Object::new()
        .field("Name", &thumbnail.name)
        .field("IsEnabled", thumbnail.is_enabled)
        .field("DestinationPositionX", thumbnail.destination_position_x)
        .field("DestinationPositionY", thumbnail.destination_position_y)
        .field("DestinationWidth", thumbnail.destination_width)
        .field("DestinationHeight", thumbnail.destination_height)
        .field("SourcePositionX", thumbnail.source_position_x)
        .field("SourcePositionY", thumbnail.source_position_y)
        .field("SourceWidth", thumbnail.source_width)
        .field("SourceHeight", thumbnail.source_height)
        .field("Opacity", thumbnail.opacity)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::test_support::{create_file, create_temp_root, remove_dir};
    use std::fs;

    fn named(name: &str) -> ThumbnailPersistent {
        ThumbnailPersistent {
            name: name.to_string(),
            ..ThumbnailPersistent::default()
        }
    }

    #[test]
    fn a_new_thumbnail_has_the_upstream_defaults() {
        // ThumbnailPersistent.cs @a52216f5: IsEnabled true, positions 0,
        // sizes 50, Opacity 255.
        let thumbnail = ThumbnailPersistent::default();
        assert_eq!(thumbnail.name, "");
        assert!(thumbnail.is_enabled);
        assert_eq!(
            (
                thumbnail.destination_position_x,
                thumbnail.destination_position_y,
                thumbnail.destination_width,
                thumbnail.destination_height,
            ),
            (0, 0, 50, 50)
        );
        assert_eq!(
            (
                thumbnail.source_position_x,
                thumbnail.source_position_y,
                thumbnail.source_width,
                thumbnail.source_height,
            ),
            (0, 0, 50, 50)
        );
        assert_eq!(thumbnail.opacity, 255);
    }

    #[test]
    fn startup_load_creates_the_empty_dashboard_file() {
        // DashboardManager.LoadThumbnails ends with SaveThumbnails even when
        // Config/Dashboard.json does not exist yet.
        let root = create_temp_root("startup_load_creates_the_empty_dashboard_file");
        assert_eq!(
            load_dashboard_thumbnails_and_save(&root).expect("fresh install"),
            Vec::<ThumbnailPersistent>::new()
        );
        assert_eq!(
            fs::read_to_string(root.join(DASHBOARD_PATH)).expect("created file"),
            "[]\n"
        );
        remove_dir(&root);
    }

    #[test]
    fn startup_load_sorts_ordinally_fills_defaults_and_writes_back() {
        // Synthetic file in the upstream shape (System.Text.Json property
        // names of ThumbnailPersistent). LoadThumbnails sorts with
        // string.Compare(.., StringComparison.Ordinal) and saves the sorted
        // list indented; fields missing from the file keep the entity
        // defaults.
        let root = create_temp_root("startup_load_sorts_ordinally");
        create_file(
            &root.join(DASHBOARD_PATH),
            r#"[{"Name":"b","SourceWidth":120,"SourceHeight":30},{"Name":"B","IsEnabled":false,"Opacity":128},{"Name":"a","DestinationPositionX":1700,"DestinationPositionY":40}]"#,
        );
        let loaded = load_dashboard_thumbnails_and_save(&root).expect("existing file");
        let names: Vec<&str> = loaded.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["B", "a", "b"]);
        assert!(!loaded[0].is_enabled);
        assert_eq!(loaded[0].opacity, 128);
        assert_eq!(loaded[0].source_width, 50);
        assert_eq!(
            (
                loaded[1].destination_position_x,
                loaded[1].destination_position_y
            ),
            (1700, 40)
        );
        assert_eq!((loaded[2].source_width, loaded[2].source_height), (120, 30));
        assert!(loaded[2].is_enabled);

        let written = fs::read_to_string(root.join(DASHBOARD_PATH)).expect("rewritten file");
        let expected_first = "[\n  {\n    \"Name\": \"B\",\n    \"IsEnabled\": false,\n    \"DestinationPositionX\": 0,\n    \"DestinationPositionY\": 0,\n    \"DestinationWidth\": 50,\n    \"DestinationHeight\": 50,\n    \"SourcePositionX\": 0,\n    \"SourcePositionY\": 0,\n    \"SourceWidth\": 50,\n    \"SourceHeight\": 50,\n    \"Opacity\": 128\n  },\n";
        assert!(
            written.starts_with(expected_first),
            "upstream key order and indentation: {written}"
        );
        assert_eq!(
            load_dashboard_thumbnails_and_save(&root).expect("reload"),
            loaded
        );
        remove_dir(&root);
    }

    #[test]
    fn ordinal_order_compares_utf16_code_units_like_dotnet() {
        // StringComparison.Ordinal compares UTF-16 code units: a supplementary
        // character (surrogate 0xD83D..) sorts before U+FF5E, while Rust's
        // str order (code points) would put U+FF5E first.
        let mut thumbnails = vec![named("\u{FF5E}"), named("\u{1F600}"), named("Z")];
        sort_dashboard_thumbnails(&mut thumbnails);
        let names: Vec<&str> = thumbnails.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["Z", "\u{1F600}", "\u{FF5E}"]);
    }

    #[test]
    fn save_sorts_and_round_trips_through_the_loader() {
        // DashboardManager.SaveThumbnails sorts before every write.
        let root = create_temp_root("dashboard_save_sorts_and_round_trips");
        let mut thumbnails = vec![
            ThumbnailPersistent {
                source_position_x: 10,
                source_position_y: 20,
                source_width: 300,
                source_height: 150,
                destination_width: 200,
                destination_height: 100,
                opacity: 0,
                ..named("Minimap")
            },
            named("Buffs"),
        ];
        save_dashboard_thumbnails(&root, &mut thumbnails).expect("save");
        assert_eq!(thumbnails[0].name, "Buffs");
        assert_eq!(
            load_dashboard_thumbnails_and_save(&root).expect("reload"),
            thumbnails
        );
        remove_dir(&root);
    }

    #[test]
    fn an_unreadable_dashboard_file_is_an_error_and_stays_untouched() {
        // Upstream would throw from the DashboardManager constructor; the
        // port reports the error and never replaces the file by an empty
        // list.
        let root = create_temp_root("dashboard_unreadable_file");
        create_file(&root.join(DASHBOARD_PATH), "{ broken");
        assert!(load_dashboard_thumbnails_and_save(&root).is_err());
        assert_eq!(
            fs::read_to_string(root.join(DASHBOARD_PATH)).expect("untouched"),
            "{ broken"
        );
        create_file(&root.join(DASHBOARD_PATH), r#"{"Name":"not a list"}"#);
        assert!(load_dashboard_thumbnails_and_save(&root).is_err());
        remove_dir(&root);
    }
}
