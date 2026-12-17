use std::fs;
use std::path::Path;

use railui_core::{ScreenDoc, pretty_json, validate_screen};
use railui_studio::state::{DiskStatus, StudioError, StudioState, recovery_path_for};
use tempfile::TempDir;

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

fn demo_project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/demo");
    copy_dir(&fixture, dir.path());
    dir
}

fn edit_file_title(path: &Path, title: &str) {
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    value["title"] = serde_json::Value::String(title.to_string());
    let text = serde_json::to_string_pretty(&value).unwrap() + "\n";
    fs::write(path, text).unwrap();
}

#[test]
fn clean_state_writes_no_recovery() {
    let dir = demo_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let path = state.recovery_path();
    assert_eq!(path, recovery_path_for(dir.path(), "posts.list"));
    assert!(!path.exists());
    assert_eq!(state.recovery_notice(), None);
    assert_eq!(state.write_recovery().unwrap(), None);
    assert!(!path.exists());
}

#[test]
fn dirty_state_writes_recovery_and_clean_state_clears_it() {
    let dir = demo_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let path = state.recovery_path();
    state.set_screen_title("Recovered draft".into());
    assert!(state.is_dirty());

    let written = state.write_recovery().unwrap().expect("recovery path");
    assert_eq!(written, path);
    assert!(path.is_file());
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"screen_id\": \"posts.list\""));
    assert!(text.contains("Recovered draft"));

    // A repeat write with no edits does not rewrite the file.
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert_eq!(state.write_recovery().unwrap(), Some(path.clone()));
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);
    assert_eq!(fs::read_to_string(&path).unwrap(), text);

    // Undoing back to the saved state makes the screen clean and clears recovery.
    assert!(state.undo());
    assert!(!state.is_dirty());
    assert_eq!(state.write_recovery().unwrap(), None);
    assert!(!path.exists());
}

#[test]
fn drop_and_reopen_restores_recovered_screen() {
    let dir = demo_project();
    let path = recovery_path_for(dir.path(), "posts.list");
    {
        let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
        state.set_screen_title("Recovered draft".into());
        state
            .set_table_columns("table-1", Some(vec!["title".into()]))
            .unwrap();
        assert!(state.is_dirty());
        state.write_recovery().unwrap().unwrap();
    }
    let disk_path = dir.path().join("screens/posts.list.json");
    assert!(
        fs::read_to_string(&disk_path)
            .unwrap()
            .contains("\"title\": \"Posts\"")
    );

    let mut state = StudioState::open(dir.path(), None).unwrap();
    assert_eq!(state.screen().id, "posts.list");
    assert_eq!(state.screen().title, "Recovered draft");
    assert_eq!(state.selection(), None);
    assert!(state.is_dirty());
    assert!(!state.can_undo());
    assert!(!state.can_redo());
    assert!(state.diagnostics().is_empty());
    assert_eq!(state.recovery_notice(), Some("Recovered unsaved edits."));
    assert_eq!(state.disk_status(), DiskStatus::Unchanged);
    assert!(
        fs::read_to_string(&disk_path)
            .unwrap()
            .contains("\"title\": \"Posts\"")
    );

    // Saving the restored screen updates disk and clears the recovery file.
    let saved = state.save().unwrap();
    assert_eq!(saved, disk_path);
    assert!(!state.is_dirty());
    assert_eq!(state.recovery_notice(), None);
    assert!(!path.exists());
    let disk_text = fs::read_to_string(&disk_path).unwrap();
    assert!(disk_text.contains("Recovered draft"));
    assert!(disk_text.contains("\"columns\""));
}

#[test]
fn recovery_matching_disk_or_corrupt_is_ignored() {
    let dir = demo_project();
    let path = recovery_path_for(dir.path(), "posts.list");
    let disk_path = dir.path().join("screens/posts.list.json");
    let disk_raw = fs::read_to_string(&disk_path).unwrap();
    let disk_screen = ScreenDoc::from_json_str(&disk_raw).unwrap();
    let disk_json = pretty_json(&disk_screen).unwrap();

    // Snapshot whose content equals the current disk file carries no edits.
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let matching = serde_json::json!({
        "version": 1,
        "screen_id": "posts.list",
        "base_saved_json": "outdated baseline\n",
        "base_disk_raw": disk_raw,
        "screen_json": disk_json,
    });
    fs::write(&path, serde_json::to_string(&matching).unwrap()).unwrap();
    let state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(state.screen().title, "Posts");
    assert!(!state.is_dirty());
    assert_eq!(state.recovery_notice(), None);
    assert!(!path.exists(), "redundant recovery snapshot is removed");

    // Corrupt recovery data is ignored and startup succeeds.
    fs::write(&path, "not json").unwrap();
    let state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(state.screen().title, "Posts");
    assert!(!state.is_dirty());
    assert_eq!(state.recovery_notice(), None);

    // Valid JSON with a schema-invalid screen (unknown table column) is ignored too.
    let mut value: serde_json::Value = serde_json::from_str(&disk_json).unwrap();
    let table_index = value["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .position(|node| node["id"] == "table-1")
        .unwrap();
    value["nodes"][table_index]["columns"] = serde_json::json!(["missing_field"]);
    let invalid_screen_json = serde_json::to_string(&value).unwrap();
    let schema = railui_core::load_schema(dir.path()).unwrap();
    let invalid_doc = ScreenDoc::from_json_str(&invalid_screen_json).unwrap();
    assert!(validate_screen(&schema, &invalid_doc).is_err());
    let invalid_snapshot = serde_json::json!({
        "version": 1,
        "screen_id": "posts.list",
        "base_saved_json": disk_json,
        "base_disk_raw": "old raw\n",
        "screen_json": invalid_screen_json,
    });
    fs::write(&path, serde_json::to_string(&invalid_snapshot).unwrap()).unwrap();
    let state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(state.screen().title, "Posts");
    assert!(!state.is_dirty());
    assert_eq!(state.recovery_notice(), None);
}

#[test]
fn save_overwrite_discard_reload_and_switch_clear_recovery() {
    let dir = demo_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let path = state.recovery_path();
    let screen_path = state.screen_path().to_path_buf();

    // Save clears.
    state.set_screen_title("Saved draft".into());
    state.write_recovery().unwrap().unwrap();
    assert!(path.is_file());
    state.save().unwrap();
    assert!(!path.exists());
    assert_eq!(state.recovery_notice(), None);

    // Save overwrite clears.
    state.set_screen_title("Overwritten draft".into());
    state.write_recovery().unwrap().unwrap();
    assert!(path.is_file());
    state.save_overwrite().unwrap();
    assert!(!path.exists());

    // Discard clears and reloads disk.
    state.set_screen_title("Discarded draft".into());
    state.write_recovery().unwrap().unwrap();
    assert!(path.is_file());
    state.discard_changes().unwrap();
    assert!(!path.exists());
    assert_eq!(state.screen().title, "Overwritten draft");

    // A clean external reload clears any recovery file.
    state.set_screen_title("Before reload".into());
    state.write_recovery().unwrap().unwrap();
    assert!(path.is_file());
    state.discard_changes().unwrap();
    assert!(!path.exists());
    edit_file_title(&screen_path, "Reloaded externally");
    assert_eq!(state.reload_if_clean().unwrap(), DiskStatus::Reloaded);
    assert_eq!(state.screen().title, "Reloaded externally");
    assert!(!path.exists());

    // A recovery snapshot for another screen is restored when switching to it.
    let mut edit_state = StudioState::open(dir.path(), Some("posts.edit")).unwrap();
    edit_state.set_screen_title("Edit recovery".into());
    edit_state.write_recovery().unwrap().unwrap();
    let edit_path = recovery_path_for(dir.path(), "posts.edit");
    assert!(edit_path.is_file());
    drop(edit_state);

    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    // A stale corrupt recovery for the old screen is removed on switch.
    let stale = dir.path().join(".railui/recovery/posts.list.json");
    fs::create_dir_all(stale.parent().unwrap()).unwrap();
    fs::write(&stale, "stale").unwrap();
    state.switch_screen("posts.edit").unwrap();
    assert!(!stale.exists());
    assert_eq!(state.screen().title, "Edit recovery");
    assert!(state.is_dirty());
    assert_eq!(state.recovery_notice(), Some("Recovered unsaved edits."));
    state.discard_changes().unwrap();
    assert!(!edit_path.exists());
}

#[test]
fn recovered_conflict_requires_overwrite_or_discard() {
    let dir = demo_project();
    let screen_path = dir.path().join("screens/posts.list.json");
    let recovery_path = recovery_path_for(dir.path(), "posts.list");
    {
        let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
        state.set_screen_title("Local recovered".into());
        state.write_recovery().unwrap().unwrap();
    }
    edit_file_title(&screen_path, "External while closed");

    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(state.screen().title, "Local recovered");
    assert!(state.is_dirty());
    assert_eq!(state.disk_status(), DiskStatus::Conflict);
    assert!(
        state
            .recovery_notice()
            .unwrap()
            .contains("file changed on disk")
    );
    assert_eq!(state.save().unwrap_err(), StudioError::ExternalChange);
    assert!(
        fs::read_to_string(&screen_path)
            .unwrap()
            .contains("External while closed")
    );
    assert!(recovery_path.is_file());

    let saved = state.save_overwrite().unwrap();
    assert_eq!(saved, screen_path);
    assert!(!state.is_dirty());
    assert_eq!(state.disk_status(), DiskStatus::Unchanged);
    assert_eq!(state.recovery_notice(), None);
    assert!(!recovery_path.exists());
    assert!(
        fs::read_to_string(&screen_path)
            .unwrap()
            .contains("Local recovered")
    );

    // Same conflict path, but choose Discard instead.
    {
        let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
        state.set_screen_title("Local again".into());
        state.write_recovery().unwrap().unwrap();
    }
    edit_file_title(&screen_path, "External again");
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(state.disk_status(), DiskStatus::Conflict);
    state.discard_changes().unwrap();
    assert_eq!(state.screen().title, "External again");
    assert!(!state.is_dirty());
    assert_eq!(state.disk_status(), DiskStatus::Unchanged);
    assert_eq!(state.recovery_notice(), None);
    assert!(!recovery_path.exists());
}

#[test]
fn recovery_write_failure_is_an_io_error() {
    let dir = demo_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    state.set_screen_title("Draft".into());
    let blocker = dir.path().join(".railui/recovery");
    fs::create_dir_all(blocker.parent().unwrap()).unwrap();
    fs::write(&blocker, "not a directory").unwrap();
    let err = state.write_recovery().unwrap_err();
    assert!(
        matches!(err, StudioError::Io { .. }),
        "unexpected error: {err}"
    );
    fs::remove_file(&blocker).unwrap();
    assert!(state.write_recovery().unwrap().is_some());
    assert!(state.recovery_path().is_file());
}
