use std::fs;

use railui_core::{
    DEFAULT_SEARCH_WEIGHT, Field, FieldType, ScreenKind, load_all_screens, load_schema,
    validate_screen,
};
use railui_data::{ListQuery, Repository};
use railui_studio::state::{FieldDraft, StudioError, StudioState, recovery_path_for};
use serde_json::json;
use tempfile::TempDir;

const SCHEMA_JSON: &str = r#"{
  "version": 1,
  "resources": [
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        { "name": "title", "type": "text", "required": false, "searchable": true, "in_list": true }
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
    { "id": "field-1", "kind": "field", "rect": { "x": 1, "y": 2, "w": 14, "h": 2 }, "field": "title" },
    { "id": "button-1", "kind": "button", "rect": { "x": 1, "y": 5, "w": 4, "h": 2 }, "label": "Save", "action": "save_record" }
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
    { "id": "field-1", "kind": "field", "rect": { "x": 1, "y": 2, "w": 14, "h": 2 }, "field": "title" },
    { "id": "button-1", "kind": "button", "rect": { "x": 1, "y": 5, "w": 4, "h": 2 }, "label": "Save", "action": "save_record" }
  ]
}"#;

const ALL_SCREENS: [(&str, &str); 3] = [
    ("posts.list.json", LIST_SCREEN),
    ("posts.new.json", NEW_SCREEN),
    ("posts.edit.json", EDIT_SCREEN),
];

fn project(screen_count: usize) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("schema.json"), SCHEMA_JSON).unwrap();
    fs::create_dir_all(dir.path().join("screens")).unwrap();
    for (name, contents) in &ALL_SCREENS[..screen_count] {
        fs::write(dir.path().join("screens").join(name), contents).unwrap();
    }
    dir
}

fn field(name: &str, ty: FieldType) -> Field {
    Field {
        name: name.to_string(),
        ty,
        required: false,
        unique: false,
        searchable: false,
        in_list: ty.default_in_list(),
        search_weight: DEFAULT_SEARCH_WEIGHT,
        references: None,
        display_field: None,
        label: None,
        default: None,
    }
}

fn migration_files(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir.path().join("migrations"))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn create_missing_screens_switches_and_refuses_bad_states() {
    let dir = project(1);
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    assert_eq!(
        state.missing_screens(),
        vec![
            ("Post".to_string(), ScreenKind::New),
            ("Post".to_string(), ScreenKind::Edit),
        ]
    );

    let id = state.create_screen("Post", ScreenKind::New).unwrap();
    assert_eq!(id, "posts.new");
    assert_eq!(state.screen().id, "posts.new");
    assert_eq!(state.screen().title, "New Post");
    assert!(!state.is_dirty());
    assert!(state.diagnostics().is_empty());
    let path = dir.path().join("screens/posts.new.json");
    assert!(path.is_file());
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("\"id\": \"posts.new\"")
    );
    let entries: Vec<String> = state.screens().iter().map(|e| e.id.clone()).collect();
    assert_eq!(entries, vec!["posts.list", "posts.new"]);
    assert_eq!(
        fs::read_to_string(dir.path().join(".railui/studio.json")).unwrap(),
        "{\"last_screen\":\"posts.new\"}\n"
    );
    assert_eq!(
        state.missing_screens(),
        vec![("Post".to_string(), ScreenKind::Edit)]
    );
    assert_eq!(
        state.create_screen("Post", ScreenKind::New).unwrap_err(),
        StudioError::ScreenExists {
            id: "posts.new".into()
        }
    );
    assert_eq!(
        state.create_screen("Nope", ScreenKind::List).unwrap_err(),
        StudioError::ResourceNotFound {
            name: "Nope".into()
        }
    );

    state.create_screen("Post", ScreenKind::Edit).unwrap();
    assert_eq!(state.screen().id, "posts.edit");
    assert!(state.missing_screens().is_empty());

    let dir2 = project(1);
    let mut dirty = StudioState::open(dir2.path(), Some("posts.list")).unwrap();
    dirty.set_screen_title("Draft".into());
    assert_eq!(
        dirty.create_screen("Post", ScreenKind::New).unwrap_err(),
        StudioError::UnsavedChanges
    );
    assert!(!dir2.path().join("screens/posts.new.json").exists());
}

#[test]
fn rename_title_and_delete_screen_guards() {
    let dir = project(3);
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    state.set_screen_title("Blog Posts".into());
    assert!(state.is_dirty());
    state.save().unwrap();
    assert_eq!(state.screen().title, "Blog Posts");
    assert!(
        fs::read_to_string(dir.path().join("screens/posts.list.json"))
            .unwrap()
            .contains("Blog Posts")
    );

    state.set_screen_title("Draft".into());
    assert_eq!(
        state.delete_current_screen().unwrap_err(),
        StudioError::UnsavedChanges
    );
    state.save().unwrap();

    let recovery = recovery_path_for(dir.path(), "posts.list");
    fs::create_dir_all(recovery.parent().unwrap()).unwrap();
    fs::write(&recovery, "stale").unwrap();
    let deleted = state.delete_current_screen().unwrap();
    assert_eq!(deleted, "posts.list");
    assert!(!dir.path().join("screens/posts.list.json").exists());
    assert!(!recovery.exists());
    assert_eq!(state.screen().id, "posts.new");
    assert!(!state.is_dirty());
    assert_eq!(
        fs::read_to_string(dir.path().join(".railui/studio.json")).unwrap(),
        "{\"last_screen\":\"posts.new\"}\n"
    );
    let entries: Vec<String> = state.screens().iter().map(|e| e.id.clone()).collect();
    assert_eq!(entries, vec!["posts.edit", "posts.new"]);
    let schema = load_schema(dir.path()).unwrap();
    assert!(validate_screen(&schema, state.screen()).is_ok());

    // Deleting the last remaining screen is refused.
    let only = project(1);
    let mut last = StudioState::open(only.path(), Some("posts.list")).unwrap();
    assert_eq!(
        last.delete_current_screen().unwrap_err(),
        StudioError::LastScreen
    );
    assert!(only.path().join("screens/posts.list.json").is_file());

    // A changed file on disk blocks deletion instead of losing that edit.
    let external = project(3);
    let mut changed = StudioState::open(external.path(), Some("posts.list")).unwrap();
    let path = external.path().join("screens/posts.list.json");
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("Posts", "External");
    fs::write(&path, text).unwrap();
    assert_eq!(
        changed.delete_current_screen().unwrap_err(),
        StudioError::ExternalChange
    );
    assert!(path.is_file());
    assert_eq!(changed.screen().id, "posts.list");
    assert!(changed.disk_status() == railui_studio::state::DiskStatus::Conflict);
}

#[test]
fn create_resource_uses_codegen_and_opens_list() {
    let dir = project(3);
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let id = state
        .create_resource(
            "Category",
            Some("categories"),
            field("name", FieldType::Text),
        )
        .unwrap();
    assert_eq!(id, "categories.list");
    assert_eq!(state.screen().id, "categories.list");
    assert_eq!(state.screen().resource, "Category");
    assert!(!state.is_dirty());
    assert!(state.missing_screens().is_empty());

    let schema = load_schema(dir.path()).unwrap();
    let category = schema.resource("Category").unwrap();
    assert_eq!(category.table, "categories");
    assert_eq!(category.fields.len(), 1);
    assert_eq!(category.fields[0].name, "name");
    for name in ["categories.list", "categories.new", "categories.edit"] {
        assert!(
            dir.path().join(format!("screens/{name}.json")).is_file(),
            "missing generated screen {name}"
        );
    }
    assert_eq!(
        fs::read_to_string(dir.path().join("screens/categories.list.json"))
            .unwrap()
            .matches("\"id\": \"categories.list\"")
            .count(),
        1
    );
    let migrations = migration_files(&dir);
    assert_eq!(migrations, vec!["0001_create_categories.sql"]);
    let sql = fs::read_to_string(dir.path().join("migrations").join(&migrations[0])).unwrap();
    assert!(sql.contains("CREATE TABLE \"categories\""));
    assert!(sql.contains("\"name\" TEXT"));
    let models = fs::read_to_string(dir.path().join("src/generated/models.rs")).unwrap();
    assert!(models.contains("pub struct Category"));
    assert!(models.contains("pub name: Option<String>"));
    let screens = load_all_screens(dir.path(), &schema).unwrap();
    assert_eq!(screens.len(), 6);

    // The default table naming adds `s`, and uses the next migration number.
    let id = state
        .create_resource("Comment", None, field("body", FieldType::Text))
        .unwrap();
    assert_eq!(id, "comments.list");
    assert_eq!(
        load_schema(dir.path())
            .unwrap()
            .resource("Comment")
            .unwrap()
            .table,
        "comments"
    );
    assert_eq!(
        migration_files(&dir),
        vec!["0001_create_categories.sql", "0002_create_comments.sql"]
    );

    let before = migration_files(&dir);
    assert!(matches!(
        state.create_resource("Category", None, field("name", FieldType::Text)),
        Err(StudioError::Validation(_))
    ));
    assert_eq!(migration_files(&dir), before);

    state.set_screen_title("Dirty".into());
    assert_eq!(
        state
            .create_resource("Tag", None, field("name", FieldType::Text))
            .unwrap_err(),
        StudioError::UnsavedChanges
    );
    assert_eq!(migration_files(&dir), before);
}

#[test]
fn add_field_uses_alter_codegen_and_validates() {
    let dir = project(3);
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let screens_before: Vec<String> = state.screens().iter().map(|e| e.id.clone()).collect();
    let mut summary = field("summary", FieldType::LongText);
    summary.searchable = true;
    summary.in_list = false;
    state.add_field("Post", summary).unwrap();
    assert_eq!(state.screen().id, "posts.list");
    assert!(!state.is_dirty());
    assert!(state.diagnostics().is_empty());
    let schema = load_schema(dir.path()).unwrap();
    let post = schema.resource("Post").unwrap();
    let added = post.field("summary").unwrap();
    assert_eq!(added.ty, FieldType::LongText);
    assert!(added.searchable);
    assert!(!added.in_list);
    assert_eq!(migration_files(&dir), vec!["0001_alter_posts.sql"]);
    let sql = fs::read_to_string(dir.path().join("migrations/0001_alter_posts.sql")).unwrap();
    assert!(sql.contains("ALTER TABLE \"posts\" ADD COLUMN \"summary\" TEXT;"));
    assert!(sql.contains("CREATE VIRTUAL TABLE \"railui_fts_posts\""));
    assert!(sql.contains("VALUES ('rebuild')"));
    assert!(
        fs::read_to_string(dir.path().join("src/generated/models.rs"))
            .unwrap()
            .contains("pub summary: Option<String>")
    );
    let screens_after: Vec<String> = state.screens().iter().map(|e| e.id.clone()).collect();
    assert_eq!(screens_after, screens_before);
    for screen in load_all_screens(dir.path(), &schema).unwrap() {
        assert!(validate_screen(&schema, &screen).is_ok());
    }

    let mut rating = field("rating", FieldType::Integer);
    rating.unique = true;
    state.add_field("Post", rating).unwrap();
    assert_eq!(
        migration_files(&dir),
        vec!["0001_alter_posts.sql", "0002_alter_posts.sql"]
    );
    let sql = fs::read_to_string(dir.path().join("migrations/0002_alter_posts.sql")).unwrap();
    assert!(sql.contains("CREATE UNIQUE INDEX \"railui_uq_posts_rating\""));
    let schema = load_schema(dir.path()).unwrap();
    assert!(schema.resource("Post").unwrap().field("rating").is_some());

    // Invalid additive fields are rejected without touching schema or files.
    let before = migration_files(&dir);
    let mut code = field("code", FieldType::Text);
    code.required = true;
    assert!(matches!(
        state.add_field("Post", code),
        Err(StudioError::Validation(_))
    ));
    assert_eq!(migration_files(&dir), before);
    assert!(
        load_schema(dir.path())
            .unwrap()
            .resource("Post")
            .unwrap()
            .field("code")
            .is_none()
    );
    assert_eq!(
        state
            .add_field("Missing", field("name", FieldType::Text))
            .unwrap_err(),
        StudioError::ResourceNotFound {
            name: "Missing".into()
        }
    );

    // A semantic schema change outside Studio blocks writes until restart.
    fs::write(
        dir.path().join("schema.json"),
        SCHEMA_JSON.replace("Post", "Article"),
    )
    .unwrap();
    assert_eq!(
        state
            .add_field("Post", field("ignored", FieldType::Text))
            .unwrap_err(),
        StudioError::SchemaChanged
    );
}

#[test]
fn field_draft_parses_defaults_and_cycles_flags() {
    let mut draft = FieldDraft::new("  title  ", FieldType::Text);
    draft.required = true;
    draft.searchable = true;
    draft.default_text = "Hello".into();
    let built = draft.to_field().unwrap();
    assert_eq!(built.name, "title");
    assert!(built.required);
    assert!(built.searchable);
    assert_eq!(built.default, Some(json!("Hello")));

    // Cycling to a non-text type turns searchable off and resets in_list to
    // the new type's default.
    assert_eq!(draft.cycle_type(), FieldType::LongText);
    assert_eq!(draft.ty, FieldType::LongText);
    assert!(draft.searchable);
    assert!(!draft.in_list);
    assert_eq!(draft.cycle_type(), FieldType::Integer);
    assert!(!draft.searchable);
    assert!(draft.in_list);
    draft.required = true;
    draft.default_text = "42".into();
    let built = draft.to_field().unwrap();
    assert_eq!(built.default, Some(json!(42)));

    // Non-text types reject invalid defaults and text-like flags stay off.
    let mut number = FieldDraft::new("count", FieldType::Integer);
    number.searchable = true;
    number.default_text = "1.5".into();
    assert!(number.parse_default().is_err());
    number.default_text = "7".into();
    let built = number.to_field().unwrap();
    assert!(!built.searchable);
    assert_eq!(built.default, Some(json!(7)));

    let mut float = FieldDraft::new("ratio", FieldType::Float);
    float.default_text = "1.5".into();
    assert_eq!(float.parse_default().unwrap(), Some(json!(1.5)));
    float.default_text = "NaN".into();
    assert!(float.parse_default().is_err());

    let mut flag = FieldDraft::new("active", FieldType::Boolean);
    flag.default_text = "True".into();
    assert_eq!(flag.parse_default().unwrap(), Some(json!(true)));
    flag.default_text = "yes".into();
    assert!(flag.parse_default().is_err());

    let mut text = FieldDraft::new("note", FieldType::Text);
    text.default_text = "  padded  ".into();
    assert_eq!(text.parse_default().unwrap(), Some(json!("  padded  ")));
    text.default_text = "  ".into();
    assert_eq!(text.parse_default().unwrap(), None);
}

#[test]
fn rename_table_moves_screens_and_preserves_rows_in_migration() {
    let dir = project(3);
    let migrations = dir.path().join("migrations");
    fs::create_dir_all(&migrations).unwrap();
    let schema0 = load_schema(dir.path()).unwrap();
    let initial_sql = railui_codegen::render_migration(&schema0, schema0.resource("Post").unwrap());
    fs::write(migrations.join("0001_create_posts.sql"), initial_sql).unwrap();
    let db_path = dir.path().join("railui.db");
    let mut repo = Repository::open(&db_path, schema0.clone()).unwrap();
    repo.apply_migrations(&migrations).unwrap();
    let mut row = serde_json::Map::new();
    row.insert("title".to_string(), json!("Hello rename"));
    repo.insert("Post", &row).unwrap();
    drop(repo);

    let mut state = StudioState::open(dir.path(), Some("posts.edit")).unwrap();
    state.set_screen_title("Draft".into());
    assert_eq!(
        state.rename_resource_table("Post", "articles").unwrap_err(),
        StudioError::UnsavedChanges
    );
    state.discard_changes().unwrap();
    let original_schema = fs::read_to_string(dir.path().join("schema.json")).unwrap();
    fs::write(
        dir.path().join("schema.json"),
        SCHEMA_JSON.replace("Post", "Article"),
    )
    .unwrap();
    assert_eq!(
        state.rename_resource_table("Post", "articles").unwrap_err(),
        StudioError::SchemaChanged
    );
    fs::write(dir.path().join("schema.json"), &original_schema).unwrap();
    assert_eq!(state.rename_resource_table("Post", "posts"), Ok(()));
    assert_eq!(
        state.rename_resource_table("Nope", "things").unwrap_err(),
        StudioError::ResourceNotFound {
            name: "Nope".into()
        }
    );

    let recovery = recovery_path_for(dir.path(), "posts.edit");
    fs::create_dir_all(recovery.parent().unwrap()).unwrap();
    fs::write(&recovery, "stale").unwrap();
    state.rename_resource_table("Post", "articles").unwrap();
    assert!(!recovery.exists());
    assert_eq!(state.screen().id, "articles.edit");
    assert_eq!(state.screen().resource, "Post");
    assert!(!state.is_dirty());
    assert!(state.diagnostics().is_empty());
    let entries: Vec<String> = state.screens().iter().map(|e| e.id.clone()).collect();
    assert_eq!(
        entries,
        vec!["articles.edit", "articles.list", "articles.new"]
    );
    for kind in ["list", "new", "edit"] {
        assert!(
            !dir.path()
                .join(format!("screens/posts.{kind}.json"))
                .exists()
        );
        let path = dir.path().join(format!("screens/articles.{kind}.json"));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("\"id\": \"articles.{kind}\"")));
        assert!(!text.contains(&format!("\"id\": \"posts.{kind}\"")));
    }
    assert_eq!(
        fs::read_to_string(dir.path().join(".railui/studio.json")).unwrap(),
        "{\"last_screen\":\"articles.edit\"}\n"
    );
    let schema = load_schema(dir.path()).unwrap();
    assert_eq!(schema.resource("Post").unwrap().table, "articles");
    assert_eq!(load_all_screens(dir.path(), &schema).unwrap().len(), 3);
    for screen in load_all_screens(dir.path(), &schema).unwrap() {
        assert!(validate_screen(&schema, &screen).is_ok());
    }

    assert_eq!(
        migration_files(&dir),
        vec!["0001_create_posts.sql", "0002_rename_posts.sql"]
    );
    let sql = fs::read_to_string(migrations.join("0002_rename_posts.sql")).unwrap();
    assert!(sql.contains("DROP TRIGGER IF EXISTS \"railui_ai_posts\";"));
    assert!(sql.contains("DROP TABLE IF EXISTS \"railui_fts_posts\";"));
    assert!(sql.contains("DROP TABLE IF EXISTS \"railui_fts_posts_cjk\";"));
    assert!(sql.contains("ALTER TABLE \"posts\" RENAME TO \"articles\";"));
    assert!(sql.contains("CREATE VIRTUAL TABLE \"railui_fts_articles\""));
    assert!(sql.contains("CREATE TRIGGER \"railui_ai_articles\""));
    assert!(sql.contains("VALUES ('rebuild')"));

    let schema1 = load_schema(dir.path()).unwrap();
    let mut repo = Repository::open(&db_path, schema1).unwrap();
    let report = repo.apply_migrations(&migrations).unwrap();
    assert_eq!(report.applied, vec!["0002_rename_posts.sql".to_string()]);
    let all = repo.list("Post", &ListQuery::default()).unwrap();
    assert_eq!(all.total, 1);
    assert_eq!(all.rows[0].get("title"), Some(&json!("Hello rename")));
    let found = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("rename".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(found.total, 1);
    let mut second = serde_json::Map::new();
    second.insert("title".to_string(), json!("Second article"));
    repo.insert("Post", &second).unwrap();
    let found_second = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("Second".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(found_second.total, 1);
}

#[test]
fn create_resource_failure_resyncs_state_from_disk() {
    let dir = project(3);
    fs::create_dir_all(dir.path().join("src/generated/models.rs")).unwrap();
    let mut state = StudioState::open(dir.path(), Some("posts.list")).unwrap();
    let err = state
        .create_resource(
            "Category",
            Some("categories"),
            field("name", FieldType::Text),
        )
        .unwrap_err();
    assert!(
        matches!(err, StudioError::Io { ref path, .. } if path.ends_with("src/generated/models.rs")),
        "unexpected error: {err:?}"
    );
    assert_eq!(state.screen().id, "posts.list");
    assert!(state.schema().resource("Category").is_some());
    let ids: Vec<String> = state.screens().iter().map(|e| e.id.clone()).collect();
    assert_eq!(
        ids,
        vec![
            "categories.edit",
            "categories.list",
            "categories.new",
            "posts.edit",
            "posts.list",
            "posts.new"
        ]
    );
    assert!(
        dir.path()
            .join("migrations/0001_create_categories.sql")
            .is_file()
    );
    assert!(dir.path().join("screens/categories.list.json").is_file());
    assert!(state.diagnostics().is_empty());
}
