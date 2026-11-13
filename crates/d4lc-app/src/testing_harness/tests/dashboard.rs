use super::*;

// ── dashboard: the Dashboard screen by real input ─────────────────────
//
// Upstream v5.5.0.0 (unchanged at a52216f5): DashboardView.xaml(.cs),
// DashboardViewModel.cs, ThumbnailPersistentVM.cs, DashboardManager.cs.
// Every step goes through the real hit-testing / key pipeline of the wired
// app and reads the persisted `Config/Dashboard.json` back.

fn stored_thumbnails() -> Vec<d4lc_config::ThumbnailPersistent> {
    let config_root = crate::actions::settings::resolve_config_root();
    d4lc_config::load_dashboard_thumbnails_and_save(&config_root)
        .unwrap_or_else(|error| harness_panic("dashboard: Dashboard.json readback", &error))
}

pub(super) fn dashboard_scenario(client: &McpClient, window: McpHandle, root: McpHandle) {
    eprintln!("[dashboard] rail entry between Affixes and Trading");
    click_on_ui("Dashboard");
    assert_eq!(
        read_ui(|app| app.get_active_tab()),
        5,
        "dashboard: the rail entry must open the Dashboard screen"
    );
    assert!(
        stored_thumbnails().is_empty(),
        "dashboard: a fresh config root starts with an empty list"
    );

    eprintln!("[dashboard] add by name");
    assert!(!read_ui(|app| app.get_dashboard_can_add()));
    type_into_field(client, window, root, "Enter name", "Buffs");
    assert!(
        read_ui(|app| app.get_dashboard_can_add()),
        "dashboard: a new non-empty name enables Add"
    );
    click_control_by_label("Add new thumbnail.");
    let stored = stored_thumbnails();
    assert_eq!(stored.len(), 1, "dashboard: Add must persist the thumbnail");
    assert_eq!(stored[0].name, "Buffs");
    assert!(
        !read_ui(|app| app.get_dashboard_can_add()),
        "dashboard: the taken name disables Add"
    );
    assert!(read_ui(|app| app.get_dashboard_fields_enabled()));

    eprintln!("[dashboard] source width keeps the destination aspect ratio");
    click_control_by_label("Source W increment");
    let stored = stored_thumbnails();
    // 50 * 50 / 51 = 49.02 -> 49 (ThumbnailPersistentVM.UpdateDestinationHeight).
    assert_eq!(
        (stored[0].source_width, stored[0].destination_height),
        (51, 49),
        "dashboard: the source width step must persist with the derived destination height"
    );

    eprintln!("[dashboard] source / destination switches are exclusive");
    click_control_by_label("Destination");
    assert!(read_ui(|app| app.get_dashboard_destination_active()));
    assert!(!read_ui(|app| app.get_dashboard_source_active()));
    click_control_by_label("Destination X increment");
    assert_eq!(stored_thumbnails()[0].destination_position_x, 1);
    click_control_by_label("Source");
    assert!(read_ui(|app| app.get_dashboard_source_active()));
    assert!(!read_ui(|app| app.get_dashboard_destination_active()));

    eprintln!("[dashboard] right click toggles IsEnabled");
    on_ui_ctx("dashboard: right click Buffs", |app| {
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(app, "Buffs")
            .next()
            .unwrap_or_else(|| panic!("dashboard: no element labelled \"Buffs\""))
            .mock_single_click(slint::platform::PointerEventButton::Right);
    });
    assert!(
        !stored_thumbnails()[0].is_enabled,
        "dashboard: a right click must persist IsEnabled=false"
    );

    eprintln!("[dashboard] delete asks first");
    click_on_label("Buffs ×");
    let (visible, dialog_id) = dialog_state();
    assert!(
        visible && dialog_id == "confirm",
        "dashboard: the x button must ask through the prompt (visible={visible}, id={dialog_id:?})"
    );
    assert_eq!(
        read_ui(|app| app.get_dialog_message().to_string()),
        "Are you sure you want to delete thumbnail: 'Buffs'?"
    );
    click_on_ui("No");
    assert!(!dialog_state().0);
    assert_eq!(
        stored_thumbnails().len(),
        1,
        "dashboard: No keeps the thumbnail"
    );
    click_on_label("Buffs ×");
    click_on_ui("Yes");
    assert!(!dialog_state().0);
    assert!(
        stored_thumbnails().is_empty(),
        "dashboard: Yes must delete and persist"
    );
    assert!(
        !read_ui(|app| app.get_dashboard_fields_enabled()),
        "dashboard: without a selection the fields are disabled"
    );
    eprintln!("[dashboard] complete");
}
