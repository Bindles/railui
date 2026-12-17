use std::fs;
use std::path::Path;

use railui_core::{
    NodeBody, NodeKind, Rect, ScreenDoc, ScreenKind, load_schema, load_screen, validate_screen,
};
use railui_studio::state::*;
use tempfile::TempDir;

const SCHEMA_JSON: &str = r#"{
  "version": 1,
  "resources": [
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        { "name": "title", "type": "text", "required": true, "searchable": true, "in_list": true },
        { "name": "body", "type": "long_text", "searchable": true, "in_list": false },
        { "name": "published", "type": "boolean", "default": false, "in_list": true }
      ]
    }
  ]
}"#;

const LIST_SCREEN: &str = r#"{
  "version": 1,
  "id": "posts.list",
  "kind": "list",
  "resource": "Post",
  "title": "Posts",
  "grid": { "cols": 24, "row_height": 32 },
  "nodes": [
    { "id": "search-1", "kind": "search", "rect": { "x": 1, "y": 0, "w": 8, "h": 2 }, "placeholder": "Search posts" },
    { "id": "table-1", "kind": "table", "rect": { "x": 1, "y": 3, "w": 22, "h": 14 } }
  ]
}"#;

const NEW_SCREEN: &str = r#"{
  "version": 1,
  "id": "posts.new",
  "kind": "new",
  "resource": "Post",
  "title": "New Post",
  "grid": { "cols": 24, "row_height": 32 },
  "nodes": [
    { "id": "heading-1", "kind": "heading", "rect": { "x": 1, "y": 0, "w": 14, "h": 2 }, "text": "New Post" },
    { "id": "field-1", "kind": "field", "rect": { "x": 1, "y": 2, "w": 14, "h": 2 }, "field": "title" },
    { "id": "field-2", "kind": "field", "rect": { "x": 1, "y": 4, "w": 14, "h": 2 }, "field": "body" },
    { "id": "field-3", "kind": "field", "rect": { "x": 1, "y": 6, "w": 14, "h": 2 }, "field": "published" },
    { "id": "button-1", "kind": "button", "rect": { "x": 1, "y": 8, "w": 4, "h": 2 }, "label": "Save", "action": "save_record" },
    { "id": "button-2", "kind": "button", "rect": { "x": 6, "y": 8, "w": 4, "h": 2 }, "label": "Back", "action": "back" }
  ]
}"#;

const EDIT_SCREEN: &str = r#"{
  "version": 1,
  "id": "posts.edit",
  "kind": "edit",
  "resource": "Post",
  "title": "Edit Post",
  "grid": { "cols": 24, "row_height": 32 },
  "nodes": [
    { "id": "heading-1", "kind": "heading", "rect": { "x": 1, "y": 0, "w": 14, "h": 2 }, "text": "Edit Post" },
    { "id": "field-1", "kind": "field", "rect": { "x": 1, "y": 2, "w": 14, "h": 2 }, "field": "title" },
    { "id": "field-2", "kind": "field", "rect": { "x": 1, "y": 4, "w": 14, "h": 2 }, "field": "body" },
    { "id": "field-3", "kind": "field", "rect": { "x": 1, "y": 6, "w": 14, "h": 2 }, "field": "published" },
    { "id": "button-1", "kind": "button", "rect": { "x": 1, "y": 8, "w": 4, "h": 2 }, "label": "Save", "action": "save_record" },
    { "id": "button-2", "kind": "button", "rect": { "x": 6, "y": 8, "w": 4, "h": 2 }, "label": "Delete", "action": "delete_record" },
    { "id": "button-3", "kind": "button", "rect": { "x": 11, "y": 8, "w": 4, "h": 2 }, "label": "Back", "action": "back" }
  ]
}"#;

fn write_project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("schema.json"), SCHEMA_JSON).unwrap();
    fs::create_dir_all(dir.path().join("screens")).unwrap();
    fs::write(dir.path().join("screens/posts.list.json"), LIST_SCREEN).unwrap();
    fs::write(dir.path().join("screens/posts.new.json"), NEW_SCREEN).unwrap();
    fs::write(dir.path().join("screens/posts.edit.json"), EDIT_SCREEN).unwrap();
    dir
}

fn list_json(nodes: &str) -> String {
    format!(
        r#"{{
  "version": 1,
  "id": "posts.list",
  "kind": "list",
  "resource": "Post",
  "title": "Posts",
  "grid": {{ "cols": 24, "row_height": 32 }},
  "nodes": [{}]
}}"#,
        nodes
    )
}

fn write_custom_list(nodes: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("schema.json"), SCHEMA_JSON).unwrap();
    fs::create_dir_all(dir.path().join("screens")).unwrap();
    fs::write(dir.path().join("screens/posts.list.json"), list_json(nodes)).unwrap();
    dir
}

fn metrics() -> CanvasMetrics {
    CanvasMetrics {
        origin_x: 100.0,
        origin_y: 50.0,
        page_width: 960.0,
        scroll_y: 0.0,
    }
}

fn edit_file_title(path: &Path, title: &str) {
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    value["title"] = serde_json::Value::String(title.to_string());
    let text = serde_json::to_string_pretty(&value).unwrap() + "\n";
    fs::write(path, text).unwrap();
}

fn node_rect(state: &StudioState, id: &str) -> Rect {
    state.screen().node(id).unwrap().rect
}

#[test]
fn open_precedence_config_and_screens_list() {
    let dir = write_project();
    let state = StudioState::open(dir.path(), None).unwrap();
    assert_eq!(state.screen().id, "posts.edit");
    let ids: Vec<&str> = state
        .screens()
        .iter()
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(ids, vec!["posts.edit", "posts.list", "posts.new"]);
    assert_eq!(state.screens()[0].kind, ScreenKind::Edit);
    assert_eq!(state.screens()[0].resource, "Post");
    assert_eq!(state.screens()[0].title, "Edit Post");
    assert!(state.screens()[0].path.ends_with("screens/posts.edit.json"));
    assert_eq!(state.selection(), None);
    assert_eq!(state.disk_status(), DiskStatus::Unchanged);
    assert!(!state.is_dirty());
    assert!(state.diagnostics().is_empty());

    let config = fs::read_to_string(dir.path().join(".railui/studio.json")).unwrap();
    assert!(config.contains("posts.edit"));

    let state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(state.screen().id, "posts.list");
    let config = fs::read_to_string(dir.path().join(".railui/studio.json")).unwrap();
    assert!(config.contains("posts.list"));

    let state = StudioState::open(dir.path(), None).unwrap();
    assert_eq!(state.screen().id, "posts.list");

    fs::write(
        dir.path().join(".railui/studio.json"),
        r#"{"last_screen":"missing.list"}"#,
    )
    .unwrap();
    let state = StudioState::open(dir.path(), None).unwrap();
    assert_eq!(state.screen().id, "posts.edit");

    fs::write(dir.path().join(".railui/studio.json"), "not json").unwrap();
    let state = StudioState::open(dir.path(), None).unwrap();
    assert_eq!(state.screen().id, "posts.edit");

    assert_eq!(
        StudioState::open(dir.path(), Some("nope.list")).unwrap_err(),
        StudioError::ScreenNotFound {
            id: "nope.list".into()
        }
    );
}

#[test]
fn open_errors_are_strict() {
    let empty = tempfile::tempdir().unwrap();
    assert!(matches!(
        StudioState::open(empty.path(), None).unwrap_err(),
        StudioError::Core(_)
    ));

    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("schema.json"), SCHEMA_JSON).unwrap();
    assert!(matches!(
        StudioState::open(dir.path(), None).unwrap_err(),
        StudioError::NoScreens { .. }
    ));
    fs::create_dir_all(dir.path().join("screens")).unwrap();
    assert!(matches!(
        StudioState::open(dir.path(), None).unwrap_err(),
        StudioError::NoScreens { .. }
    ));

    fs::write(dir.path().join("screens/posts.list.json"), "{ broken").unwrap();
    assert!(matches!(
        StudioState::open(dir.path(), None).unwrap_err(),
        StudioError::Json { .. }
    ));

    fs::write(
        dir.path().join("screens/posts.list.json"),
        list_json(r#"{ "id": "table-1", "kind": "table", "rect": { "x": 1, "y": 3, "w": 22, "h": 14 }, "columns": ["nope"] }"#),
    )
    .unwrap();
    assert!(matches!(
        StudioState::open(dir.path(), None).unwrap_err(),
        StudioError::Core(_)
    ));

    // A broken sibling screen must block startup, not be skipped silently.
    let dir = write_project();
    fs::write(dir.path().join("screens/posts.new.json"), "{ broken").unwrap();
    assert!(StudioState::open(dir.path(), Some("posts.list")).is_err());
}

#[test]
fn save_roundtrip_and_undo_dirty_state() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    state.set_screen_title("Blog Posts".into());
    assert!(state.is_dirty());
    assert!(state.diagnostics().is_empty());
    let path = state.save().unwrap();
    assert!(path.ends_with("screens/posts.list.json"));
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.ends_with('\n'));
    assert!(saved.starts_with("{\n"));
    let parsed = ScreenDoc::from_json_str(&saved).unwrap();
    assert_eq!(&parsed, state.screen());
    let schema = load_schema(dir.path()).unwrap();
    let loaded = load_screen(dir.path(), &schema, &path).unwrap();
    assert_eq!(&loaded, state.screen());
    assert_eq!(state.screen().title, "Blog Posts");
    assert!(!state.is_dirty());
    assert_eq!(state.screens()[1].title, "Blog Posts");

    let leftovers: Vec<String> = fs::read_dir(dir.path().join("screens"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp-"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temp files left behind: {leftovers:?}"
    );

    assert!(state.undo());
    assert_eq!(state.screen().title, "Posts");
    assert!(state.is_dirty());
    assert!(state.redo());
    assert_eq!(state.screen().title, "Blog Posts");
    assert!(!state.is_dirty());
    assert!(!state.can_redo());
}

#[test]
fn default_nodes_have_expected_properties() {
    let dir = write_project();
    let mut form = StudioState::open(dir.path(), Some("posts.new")).unwrap();
    let heading = form.add_node(NodeKind::Heading).unwrap();
    assert_eq!(heading, "heading-2");
    assert!(matches!(
        &form.screen().node(&heading).unwrap().body,
        NodeBody::Heading { text } if text == "Heading"
    ));
    let text = form.add_node(NodeKind::Text).unwrap();
    assert_eq!(text, "text-1");
    assert!(matches!(
        &form.screen().node(&text).unwrap().body,
        NodeBody::Text { text } if text == "Text"
    ));
    let field = form.add_node(NodeKind::Field).unwrap();
    assert_eq!(field, "field-4");
    assert!(matches!(
        &form.screen().node(&field).unwrap().body,
        NodeBody::Field { field, label: None } if field == "title"
    ));
    let button = form.add_node(NodeKind::Button).unwrap();
    assert_eq!(button, "button-3");
    assert!(matches!(
        &form.screen().node(&button).unwrap().body,
        NodeBody::Button { label, action } if label == "Save" && action == "save_record"
    ));
    let search = form.add_node(NodeKind::Search).unwrap();
    assert_eq!(search, "search-1");
    assert!(matches!(
        &form.screen().node(&search).unwrap().body,
        NodeBody::Search { placeholder: Some(value) } if value == "Search"
    ));
    let table = form.add_node(NodeKind::Table).unwrap();
    assert_eq!(table, "table-1");
    assert!(matches!(
        &form.screen().node(&table).unwrap().body,
        NodeBody::Table { columns: None }
    ));
    let divider = form.add_node(NodeKind::Divider).unwrap();
    assert_eq!(divider, "divider-1");
    for node in &form.screen().nodes {
        let min = node.min_size();
        assert!(node.rect.w >= min.w && node.rect.h >= min.h);
        assert!(node.rect.x >= 0 && node.rect.y >= 0);
        assert!(node.rect.x + node.rect.w <= 24);
        assert!(node.rect.y + node.rect.h <= 120);
    }

    let mut list = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let new_button = list.add_node(NodeKind::Button).unwrap();
    assert_eq!(new_button, "button-1");
    assert!(matches!(
        &list.screen().node(&new_button).unwrap().body,
        NodeBody::Button { label, action } if label == "New" && action == "new_record"
    ));
    let list_field = list.add_node(NodeKind::Field).unwrap();
    assert!(matches!(
        &list.screen().node(&list_field).unwrap().body,
        NodeBody::Field { field, label: None } if field == "title"
    ));
}

#[test]
fn add_placement_first_free_slot_and_id_reuse() {
    let dir = write_custom_list(
        r#"{ "id": "table-1", "kind": "table", "rect": { "x": 0, "y": 0, "w": 8, "h": 4 } }"#,
    );
    let mut state = StudioState::open(dir.path(), None).unwrap();
    let first = state.add_node(NodeKind::Divider).unwrap();
    assert_eq!(first, "divider-1");
    assert_eq!(node_rect(&state, &first), Rect::new(0, 4, 22, 1));
    let second = state.add_node(NodeKind::Divider).unwrap();
    assert_eq!(second, "divider-2");
    assert_eq!(node_rect(&state, &second), Rect::new(0, 5, 22, 1));

    state.select(Some("divider-1"));
    state.delete_selected().unwrap();
    let reused = state.add_node(NodeKind::Divider).unwrap();
    assert_eq!(reused, "divider-1");
    assert_eq!(node_rect(&state, &reused), Rect::new(0, 4, 22, 1));
    assert_eq!(state.selection(), Some("divider-1"));
}

#[test]
fn hit_testing_prefers_handles_then_topmost_then_empty() {
    let dir = write_custom_list(
        r#"
        { "id": "heading-1", "kind": "heading", "rect": { "x": 0, "y": 0, "w": 8, "h": 2 }, "text": "Back" },
        { "id": "text-1", "kind": "text", "rect": { "x": 0, "y": 0, "w": 8, "h": 2 }, "text": "Top" },
        { "id": "table-1", "kind": "table", "rect": { "x": 0, "y": 10, "w": 8, "h": 4 } }
        "#,
    );
    let mut state = StudioState::open(dir.path(), None).unwrap();
    let m = metrics();

    // Topmost node is the last one in `nodes` (text-1), not heading-1.
    assert_eq!(
        state.pointer_down(PointerPx::new(110.0, 60.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(state.selection(), Some("text-1"));
    assert_eq!(
        state.pointer_up(PointerPx::new(110.0, 60.0), &m),
        PointerOutcome::Selected(Some("text-1".into()))
    );
    assert!(!state.can_undo());
    assert!(!state.is_dirty());

    // Selected handles win over the overlapping heading below.
    let east = (420.0, 82.0);
    assert_eq!(
        state.pointer_down(PointerPx::new(east.0, east.1), &m),
        PointerOutcome::DragStarted
    );
    let preview = state.drag_preview().unwrap();
    assert_eq!(preview.node_id.as_deref(), Some("text-1"));
    assert_eq!(preview.mode, DragModeKind::Resize(ResizeHandle::East));
    state.cancel_pointer();

    let se = (420.0, 114.0);
    assert_eq!(
        state.pointer_down(PointerPx::new(se.0, se.1), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(
        state.drag_preview().unwrap().mode,
        DragModeKind::Resize(ResizeHandle::SouthEast)
    );
    state.cancel_pointer();

    // Empty canvas clears selection.
    assert_eq!(
        state.pointer_down(PointerPx::new(900.0, 300.0), &m),
        PointerOutcome::Selected(None)
    );
    assert_eq!(state.selection(), None);

    // Outside the page is a no-op.
    assert_eq!(
        state.pointer_down(PointerPx::new(50.0, 40.0), &m),
        PointerOutcome::None
    );
    assert_eq!(state.selection(), None);

    // Table hit works and selecting it does not dirty.
    assert_eq!(
        state.pointer_down(PointerPx::new(150.0, 400.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(state.selection(), Some("table-1"));
    state.cancel_pointer();
    assert!(!state.is_dirty());
}

#[test]
fn move_drag_previews_then_commits_once() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let m = metrics();

    assert_eq!(
        state.pointer_down(PointerPx::new(200.0, 70.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(state.selection(), Some("search-1"));
    state.pointer_move(PointerPx::new(240.0, 102.0), &m);
    let preview = state.drag_preview().unwrap().clone();
    assert_eq!(preview.mode, DragModeKind::Move);
    assert_eq!(preview.rect, Rect::new(2, 1, 8, 2));
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 8, 2));
    assert!(!state.is_dirty());
    assert!(!state.can_undo());

    assert_eq!(
        state.pointer_up(PointerPx::new(240.0, 102.0), &m),
        PointerOutcome::Committed
    );
    assert_eq!(node_rect(&state, "search-1"), Rect::new(2, 1, 8, 2));
    assert!(state.is_dirty());
    assert!(state.can_undo());
    assert!(state.drag_preview().is_none());

    assert!(state.undo());
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 8, 2));
    assert!(!state.is_dirty());
    assert!(state.redo());
    assert_eq!(node_rect(&state, "search-1"), Rect::new(2, 1, 8, 2));
    assert!(state.is_dirty());

    // A plain click that does not move a cell adds no history.
    let mut click = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(
        click.pointer_down(PointerPx::new(200.0, 70.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(
        click.pointer_up(PointerPx::new(201.0, 71.0), &m),
        PointerOutcome::Selected(Some("search-1".into()))
    );
    assert!(!click.can_undo());
    assert!(!click.is_dirty());

    // Pointer down/up on empty canvas has no pending drag.
    assert_eq!(
        click.pointer_down(PointerPx::new(900.0, 620.0), &m),
        PointerOutcome::Selected(None)
    );
    assert_eq!(
        click.pointer_up(PointerPx::new(900.0, 620.0), &m),
        PointerOutcome::None
    );
}

#[test]
fn drag_clamps_and_cancel_keeps_screen_unchanged() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let m = metrics();

    assert_eq!(
        state.pointer_down(PointerPx::new(200.0, 70.0), &m),
        PointerOutcome::DragStarted
    );
    state.pointer_move(PointerPx::new(-100.0, -100.0), &m);
    assert_eq!(state.drag_preview().unwrap().rect, Rect::new(0, 0, 8, 2));
    state.pointer_move(PointerPx::new(5000.0, 5000.0), &m);
    assert_eq!(state.drag_preview().unwrap().rect, Rect::new(16, 118, 8, 2));
    assert_eq!(
        state.pointer_up(PointerPx::new(5000.0, 5000.0), &m),
        PointerOutcome::Cancelled
    );
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 8, 2));
    assert!(!state.is_dirty());
    assert!(!state.can_undo());
    assert!(state.drag_preview().is_none());

    // Cancel with the explicit escape hatch.
    assert_eq!(
        state.pointer_down(PointerPx::new(200.0, 70.0), &m),
        PointerOutcome::DragStarted
    );
    state.pointer_move(PointerPx::new(240.0, 102.0), &m);
    state.cancel_pointer();
    assert!(state.drag_preview().is_none());
    assert_eq!(
        state.pointer_up(PointerPx::new(240.0, 102.0), &m),
        PointerOutcome::None
    );
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 8, 2));
    assert!(!state.is_dirty());

    // A second pointer-down while dragging cancels the active drag.
    assert_eq!(
        state.pointer_down(PointerPx::new(200.0, 70.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(
        state.pointer_down(PointerPx::new(210.0, 75.0), &m),
        PointerOutcome::Cancelled
    );
    assert!(state.drag_preview().is_none());
    assert!(!state.is_dirty());

    // Outside pointer-down leaves the selection alone.
    assert_eq!(
        state.pointer_down(PointerPx::new(50.0, 40.0), &m),
        PointerOutcome::None
    );
    assert_eq!(state.selection(), Some("search-1"));
}

#[test]
fn scroll_metrics_and_pointer_mapping() {
    let mut m = metrics();
    m.scroll_y = 100.0;
    assert_eq!(m.cell_w(), 40.0);
    assert_eq!(m.cell_at(PointerPx::new(300.0, 270.0)), (5, 10));
    assert_eq!(m.rect_px(Rect::new(1, 3, 8, 2)), (140.0, 46.0, 320.0, 64.0));

    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(
        state.pointer_down(PointerPx::new(300.0, 270.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(state.selection(), Some("table-1"));
    state.pointer_move(PointerPx::new(340.0, 302.0), &m);
    assert_eq!(state.drag_preview().unwrap().rect, Rect::new(2, 4, 22, 14));
    assert_eq!(
        state.pointer_up(PointerPx::new(340.0, 302.0), &m),
        PointerOutcome::Committed
    );
    assert_eq!(node_rect(&state, "table-1"), Rect::new(2, 4, 22, 14));
}

#[test]
fn resize_handles_clamp_minimum_and_undo() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let m = metrics();

    // East handle of search-1: x 140..460, y 50..114.
    state.select(Some("search-1"));
    assert_eq!(
        state.pointer_down(PointerPx::new(460.0, 82.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(
        state.drag_preview().unwrap().mode,
        DragModeKind::Resize(ResizeHandle::East)
    );
    state.pointer_move(PointerPx::new(500.0, 82.0), &m);
    assert_eq!(state.drag_preview().unwrap().rect, Rect::new(1, 0, 9, 2));
    assert_eq!(
        state.pointer_up(PointerPx::new(500.0, 82.0), &m),
        PointerOutcome::Committed
    );
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 9, 2));
    assert!(state.is_dirty());
    assert!(state.undo());
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 8, 2));

    // SouthEast handle.
    state.select(Some("search-1"));
    assert_eq!(
        state.pointer_down(PointerPx::new(460.0, 114.0), &m),
        PointerOutcome::DragStarted
    );
    state.pointer_move(PointerPx::new(500.0, 146.0), &m);
    assert_eq!(state.drag_preview().unwrap().rect, Rect::new(1, 0, 9, 3));
    assert_eq!(
        state.pointer_up(PointerPx::new(500.0, 146.0), &m),
        PointerOutcome::Committed
    );
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 9, 3));
    assert!(state.undo());

    // South handle only changes height.
    state.select(Some("search-1"));
    assert_eq!(
        state.pointer_down(PointerPx::new(300.0, 114.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(
        state.drag_preview().unwrap().mode,
        DragModeKind::Resize(ResizeHandle::South)
    );
    state.pointer_move(PointerPx::new(300.0, 178.0), &m);
    assert_eq!(state.drag_preview().unwrap().rect, Rect::new(1, 0, 8, 4));
    assert_eq!(
        state.pointer_up(PointerPx::new(300.0, 178.0), &m),
        PointerOutcome::Committed
    );
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 8, 4));
    assert!(state.undo());

    // Minimum width is enforced.
    state.select(Some("search-1"));
    assert_eq!(
        state.pointer_down(PointerPx::new(460.0, 82.0), &m),
        PointerOutcome::DragStarted
    );
    state.pointer_move(PointerPx::new(110.0, 82.0), &m);
    assert_eq!(state.drag_preview().unwrap().rect, Rect::new(1, 0, 4, 2));
    assert_eq!(
        state.pointer_up(PointerPx::new(110.0, 82.0), &m),
        PointerOutcome::Committed
    );
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 4, 2));
    assert!(state.undo());

    // Resize cannot pass the right edge.
    state.select(Some("search-1"));
    assert_eq!(
        state.pointer_down(PointerPx::new(460.0, 82.0), &m),
        PointerOutcome::DragStarted
    );
    state.pointer_move(PointerPx::new(1059.0, 82.0), &m);
    assert_eq!(state.drag_preview().unwrap().rect, Rect::new(1, 0, 23, 2));
    assert_eq!(
        state.pointer_up(PointerPx::new(1059.0, 82.0), &m),
        PointerOutcome::Committed
    );
    assert_eq!(node_rect(&state, "search-1"), Rect::new(1, 0, 23, 2));
    assert!(state.undo());

    // No-op resize adds no history and does not dirty.
    let mut noop = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    noop.select(Some("search-1"));
    assert_eq!(
        noop.pointer_down(PointerPx::new(460.0, 114.0), &m),
        PointerOutcome::DragStarted
    );
    assert_eq!(
        noop.pointer_up(PointerPx::new(460.0, 114.0), &m),
        PointerOutcome::Selected(Some("search-1".into()))
    );
    assert!(!noop.can_undo());
    assert!(!noop.is_dirty());
}

#[test]
fn duplicate_and_delete_restore_selection_with_undo() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    state.select(Some("search-1"));
    let new_id = state.duplicate_selected().unwrap();
    assert_eq!(new_id, "search-2");
    assert_eq!(node_rect(&state, &new_id), Rect::new(2, 1, 8, 2));
    assert_eq!(state.selection(), Some("search-2"));
    assert!(matches!(
        &state.screen().node("search-2").unwrap().body,
        NodeBody::Search { placeholder: Some(value) } if value == "Search posts"
    ));
    assert!(state.is_dirty());
    assert!(state.undo());
    assert!(state.screen().node("search-2").is_none());
    assert_eq!(state.selection(), Some("search-1"));
    assert!(!state.is_dirty());
    assert!(state.redo());
    assert!(state.screen().node("search-2").is_some());
    assert_eq!(state.selection(), Some("search-2"));

    state.delete_selected().unwrap();
    assert!(state.screen().node("search-2").is_none());
    assert_eq!(state.selection(), None);
    // Deleting the duplicate returns the screen to its saved bytes.
    assert!(!state.is_dirty());
    assert!(state.undo());
    assert!(state.screen().node("search-2").is_some());
    assert_eq!(state.selection(), Some("search-2"));
    assert!(state.is_dirty());

    state.select(None);
    assert_eq!(
        state.duplicate_selected().unwrap_err(),
        StudioError::NodeNotFound { id: String::new() }
    );
    assert!(state.delete_selected().is_ok());

    // Duplicating at the right edge clamps the shifted copy inside the grid.
    let dir = write_custom_list(
        r#"{ "id": "table-1", "kind": "table", "rect": { "x": 2, "y": 3, "w": 22, "h": 14 } }"#,
    );
    let mut edge = StudioState::open(dir.path(), None).unwrap();
    edge.select(Some("table-1"));
    let copy = edge.duplicate_selected().unwrap();
    assert_eq!(copy, "table-2");
    assert_eq!(node_rect(&edge, &copy), Rect::new(2, 4, 22, 14));
}

#[test]
fn history_is_bounded_and_new_edits_clear_redo() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    for index in 0..70 {
        state.select(Some("search-1"));
        state.set_screen_title(format!("Title {index}"));
    }
    let mut undos = 0;
    while state.undo() {
        undos += 1;
    }
    assert_eq!(undos, STUDIO_HISTORY_LIMIT);
    assert_eq!(state.screen().title, "Title 5");
    assert!(!state.can_undo());

    let mut redos = 0;
    while state.redo() {
        redos += 1;
    }
    assert_eq!(redos, STUDIO_HISTORY_LIMIT);
    assert_eq!(state.screen().title, "Title 69");

    assert!(state.undo());
    assert_eq!(state.screen().title, "Title 68");
    assert!(state.can_redo());
    state.select(Some("search-1"));
    state.set_screen_title("Fresh".into());
    assert!(!state.can_redo());
    assert!(state.undo());
    assert_eq!(state.screen().title, "Title 68");
}

#[test]
fn text_edits_coalesce_and_selection_resets_coalescing() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    state.set_screen_title("A".into());
    state.set_screen_title("AB".into());
    state.set_screen_title("ABC".into());
    assert!(state.can_undo());
    assert!(state.undo());
    assert_eq!(state.screen().title, "Posts");
    assert!(!state.can_undo());
    assert!(state.redo());
    assert_eq!(state.screen().title, "ABC");

    // A drag start resets coalescing.
    let mut dragged = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    dragged.select(Some("search-1"));
    dragged.set_screen_title("A".into());
    dragged.set_screen_title("AB".into());
    assert_eq!(
        dragged.pointer_down(PointerPx::new(200.0, 70.0), &metrics()),
        PointerOutcome::DragStarted
    );
    dragged.cancel_pointer();
    dragged.set_screen_title("ABC".into());
    assert!(dragged.undo());
    assert_eq!(dragged.screen().title, "AB");
    assert!(dragged.undo());
    assert_eq!(dragged.screen().title, "Posts");

    // Different properties do not share coalescing keys.
    let mut form = StudioState::open(dir.path(), Some("posts.new")).unwrap();
    form.set_node_text("heading-1", "One".into()).unwrap();
    form.set_node_text("heading-1", "Two".into()).unwrap();
    form.set_screen_title("Changed".into());
    assert!(form.undo());
    assert_eq!(form.screen().title, "New Post");
    assert!(matches!(
        &form.screen().node("heading-1").unwrap().body,
        NodeBody::Heading { text } if text == "Two"
    ));
    assert!(form.undo());
    assert!(matches!(
        &form.screen().node("heading-1").unwrap().body,
        NodeBody::Heading { text } if text == "New Post"
    ));

    // Undo resets coalescing so the next edit is its own step.
    let mut after_undo = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    after_undo.set_screen_title("A".into());
    assert!(after_undo.undo());
    after_undo.set_screen_title("B".into());
    assert!(after_undo.undo());
    assert_eq!(after_undo.screen().title, "Posts");

    // No-op edits do not add history or dirty the screen.
    let mut noop = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    noop.set_screen_title("Posts".into());
    noop.set_node_text("search-1", "ignored".into())
        .unwrap_err();
    assert!(!noop.can_undo());
    assert!(!noop.is_dirty());
    assert!(noop.can_undo() == false);
}

#[test]
fn property_setters_and_errors() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.edit")).unwrap();

    assert_eq!(
        state.set_button_label("nope", "X".into()).unwrap_err(),
        StudioError::NodeNotFound { id: "nope".into() }
    );
    assert_eq!(
        state.set_node_text("field-1", "X".into()).unwrap_err(),
        StudioError::WrongNodeKind {
            id: "field-1".into()
        }
    );
    assert_eq!(state.set_button_action("button-1", "".into()).unwrap(), ());
    assert!(
        state
            .diagnostics()
            .iter()
            .any(|error| error.code == "RAILUI_NODE_ACTION")
    );
    state
        .set_button_action("button-1", "save_record".into())
        .unwrap();
    assert!(state.diagnostics().is_empty());

    // Optional empty label normalizes to None, and is not dirty after restore.
    state
        .set_field_binding("field-1", "title".into(), Some("".into()))
        .unwrap();
    assert!(matches!(
        &state.screen().node("field-1").unwrap().body,
        NodeBody::Field { field, label: None } if field == "title"
    ));

    state.set_node_text("heading-1", "Custom".into()).unwrap();
    state.set_button_label("button-1", "Store".into()).unwrap();
    state
        .set_search_placeholder("missing", "x".into())
        .unwrap_err();
    state.set_table_columns("table-1", None).unwrap_err();
    assert_eq!(
        state
            .set_table_columns("button-1", Some(vec!["title".into()]))
            .unwrap_err(),
        StudioError::WrongNodeKind {
            id: "button-1".into()
        }
    );
    state.set_screen_title("Edit".into());
    assert!(state.is_dirty());
    state.save().unwrap();
    assert!(!state.is_dirty());
}

#[test]
fn validation_blocks_save_until_diagnostics_clear() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let path = state.screen_path().to_path_buf();
    let original = fs::read_to_string(&path).unwrap();

    state.set_screen_title(String::new());
    assert!(state.is_dirty());
    assert!(
        state
            .diagnostics()
            .iter()
            .any(|error| error.code == "RAILUI_SCREEN_TITLE")
    );
    match state.save().unwrap_err() {
        StudioError::Validation(errors) => {
            assert!(
                errors
                    .iter()
                    .any(|error| error.code == "RAILUI_SCREEN_TITLE")
            );
        }
        other => panic!("expected Validation, got {other:?}"),
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    assert!(state.is_dirty());

    state.set_screen_title("Posts".into());
    assert!(state.diagnostics().is_empty());
    assert!(!state.is_dirty());

    // Empty table columns and table removal are rejected.
    state.set_table_columns("table-1", Some(vec![])).unwrap();
    assert!(
        state
            .diagnostics()
            .iter()
            .any(|error| error.code == "RAILUI_NODE_COLUMNS")
    );
    assert!(state.save().is_err());
    state.set_table_columns("table-1", None).unwrap();
    assert!(state.diagnostics().is_empty());

    state.select(Some("table-1"));
    state.delete_selected().unwrap();
    assert!(
        state
            .diagnostics()
            .iter()
            .any(|error| error.code == "RAILUI_SCREEN_NO_TABLE")
    );
    assert!(matches!(state.save(), Err(StudioError::Validation(_))));
    assert!(state.undo());
    assert!(state.diagnostics().is_empty());
    state.save().unwrap();

    // Unknown field binding on the edit form.
    let mut form = StudioState::open(dir.path(), Some("posts.edit")).unwrap();
    let form_path = form.screen_path().to_path_buf();
    let form_original = fs::read_to_string(&form_path).unwrap();
    form.set_field_binding("field-1", "nope".into(), None)
        .unwrap();
    assert!(
        form.diagnostics()
            .iter()
            .any(|error| error.code == "RAILUI_NODE_FIELD")
    );
    assert!(matches!(form.save(), Err(StudioError::Validation(_))));
    assert_eq!(fs::read_to_string(&form_path).unwrap(), form_original);
    form.set_field_binding("field-1", "title".into(), None)
        .unwrap();
    assert!(form.diagnostics().is_empty());
    form.save().unwrap();
    assert!(!form.is_dirty());

    // Empty heading and empty button label are rejected.
    form.set_node_text("heading-1", "".into()).unwrap();
    assert!(
        form.diagnostics()
            .iter()
            .any(|error| error.code == "RAILUI_NODE_TEXT")
    );
    form.set_node_text("heading-1", "Edit Post".into()).unwrap();
    form.set_button_label("button-1", "".into()).unwrap();
    assert!(
        form.diagnostics()
            .iter()
            .any(|error| error.code == "RAILUI_NODE_LABEL")
    );
    form.set_button_label("button-1", "Save".into()).unwrap();
    assert!(form.diagnostics().is_empty());
}

#[test]
fn external_change_conflict_overwrite_and_discard() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let path = state.screen_path().to_path_buf();

    // Clean external edit reloads and clears history/selection.
    state.select(Some("search-1"));
    edit_file_title(&path, "External");
    assert_eq!(state.poll_external_change().unwrap(), DiskStatus::Reloaded);
    assert_eq!(state.screen().title, "External");
    assert_eq!(state.selection(), None);
    assert!(!state.can_undo());
    assert!(!state.can_redo());
    assert!(!state.is_dirty());
    assert_eq!(state.screens()[1].title, "External");
    assert_eq!(state.poll_external_change().unwrap(), DiskStatus::Unchanged);
    assert_eq!(state.reload_if_clean().unwrap(), DiskStatus::Unchanged);

    // Dirty local edit + external edit creates a conflict.
    state.set_screen_title("Local".into());
    edit_file_title(&path, "External 2");
    assert_eq!(state.poll_external_change().unwrap(), DiskStatus::Conflict);
    assert_eq!(state.disk_status(), DiskStatus::Conflict);
    assert_eq!(state.screen().title, "Local");
    assert!(state.is_dirty());
    assert_eq!(state.save().unwrap_err(), StudioError::ExternalChange);
    assert!(fs::read_to_string(&path).unwrap().contains("External 2"));
    assert_eq!(state.disk_status(), DiskStatus::Conflict);

    let saved = state.save_overwrite().unwrap();
    assert_eq!(saved, path);
    assert!(!state.is_dirty());
    assert_eq!(state.disk_status(), DiskStatus::Unchanged);
    assert!(fs::read_to_string(&path).unwrap().contains("Local"));
    assert_eq!(state.poll_external_change().unwrap(), DiskStatus::Unchanged);

    // Discard reloads the file and clears local edits/history.
    state.set_screen_title("Local 2".into());
    assert!(state.is_dirty());
    state.discard_changes().unwrap();
    assert_eq!(state.screen().title, "Local");
    assert!(!state.is_dirty());
    assert_eq!(state.selection(), None);
    assert!(!state.can_undo());
    assert!(!state.can_redo());
    assert_eq!(state.disk_status(), DiskStatus::Unchanged);

    // reload_if_clean also reports Conflict for dirty external changes.
    state.set_screen_title("Local 3".into());
    edit_file_title(&path, "External 3");
    assert_eq!(state.reload_if_clean().unwrap(), DiskStatus::Conflict);
    assert_eq!(state.screen().title, "Local 3");
    state.discard_changes().unwrap();
    assert_eq!(state.screen().title, "External 3");
}

#[test]
fn switch_screen_requires_saved_state_and_restores_last_screen() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    state.set_screen_title("Dirty".into());
    assert_eq!(
        state.switch_screen("posts.edit").unwrap_err(),
        StudioError::UnsavedChanges
    );
    assert_eq!(state.screen().id, "posts.list");
    state.save().unwrap();
    state.switch_screen("posts.edit").unwrap();
    assert_eq!(state.screen().id, "posts.edit");
    assert_eq!(state.selection(), None);
    assert!(!state.can_undo());
    assert!(!state.can_redo());
    assert_eq!(
        state.screen_path(),
        dir.path().join("screens/posts.edit.json")
    );
    let config = fs::read_to_string(dir.path().join(".railui/studio.json")).unwrap();
    assert!(config.contains("posts.edit"));
    assert_eq!(
        StudioState::open(dir.path(), None).unwrap().screen().id,
        "posts.edit"
    );
    assert_eq!(
        state.switch_screen("nope.list").unwrap_err(),
        StudioError::ScreenNotFound {
            id: "nope.list".into()
        }
    );
    state.switch_screen("posts.list").unwrap();
    assert_eq!(state.screen().id, "posts.list");
    assert!(!state.is_dirty());
}

#[test]
fn table_columns_edit_saves_valid_json_and_undo_works() {
    let dir = write_project();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    state.select(Some("table-1"));
    state
        .set_table_columns("table-1", Some(vec!["title".into(), "published".into()]))
        .unwrap();
    assert!(state.diagnostics().is_empty());
    let path = state.save().unwrap();
    let saved = ScreenDoc::from_json_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(matches!(
        &saved.node("table-1").unwrap().body,
        NodeBody::Table { columns: Some(columns) } if columns == &vec!["title".to_string(), "published".to_string()]
    ));
    assert!(state.undo());
    assert!(matches!(
        &state.screen().node("table-1").unwrap().body,
        NodeBody::Table { columns: None }
    ));
    assert!(state.is_dirty());
    let schema = load_schema(dir.path()).unwrap();
    assert!(validate_screen(&schema, state.screen()).is_ok());
}

#[test]
fn validation_pages_have_expected_bounds_math() {
    let dir = write_project();
    let state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(state.page_rows(), 20);
    assert_eq!(state.page_height_px(), 640.0);

    let m = CanvasMetrics {
        origin_x: 0.0,
        origin_y: 0.0,
        page_width: 1200.0,
        scroll_y: 0.0,
    };
    assert_eq!(m.cell_w(), 50.0);
    assert_eq!(m.cell_at(PointerPx::new(0.0, 0.0)), (0, 0));
    assert_eq!(m.cell_at(PointerPx::new(49.9, 31.9)), (0, 0));
    assert_eq!(m.rect_px(Rect::new(1, 0, 8, 2)), (50.0, 0.0, 400.0, 64.0));
    assert_eq!(m.cell_w(), 50.0);
}
