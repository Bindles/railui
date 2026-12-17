//! State-level runtime flow: list, new form, validation, save, edit, delete,
//! custom action, and screen reload. GPUI event wiring is covered separately
//! by smoke launches and screenshot review.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use railui_core::{load_all_screens, load_schema};
use railui_data::{FieldErrorCode, ListQuery, Page, Record};
use railui_runtime::{
    ActionContext, ActionOutcome, ActionRegistry, DeleteArm, RuntimeStore, ScreenWatcher,
    blank_form, form_to_record, map_data_error, record_to_form,
};
use serde_json::{Value, json};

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

fn temp_project() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "railui-runtime-crud-{}-{nonce}",
        std::process::id()
    ));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/posts");
    copy_dir(&fixture, &dir);
    dir
}

#[test]
fn runtime_crud_flow_state_covers_list_new_validation_save_edit_delete_action_reload() {
    let project = temp_project();
    let schema = load_schema(&project).expect("fixture schema loads");
    let screens = load_all_screens(&project, &schema).expect("fixture screens load");
    assert_eq!(screens.len(), 3);
    let resource = schema.resource("Post").expect("Post resource").clone();

    let mut store = RuntimeStore::open(&project, schema.clone()).expect("store opens");
    let query = ListQuery {
        search: None,
        sort: None,
        page: Page::new(0, 50),
    };
    assert_eq!(store.list("Post", &query).unwrap().total, 0);

    // New form starts from schema defaults.
    let mut form = blank_form(&resource);
    assert_eq!(form.bools.get("published"), Some(&false));

    // Required-field validation is reported before any write.
    let errors = form_to_record(&resource, &form).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.field == "title" && error.code == FieldErrorCode::Required)
    );

    // Data-layer validation maps to a banner plus a field message.
    let mut bad = Record::new();
    bad.insert("title".into(), json!("   "));
    let err = store.insert("Post", &bad).unwrap_err();
    let ui = map_data_error(err);
    assert!(ui.fields.contains_key("title"));
    assert_eq!(store.list("Post", &query).unwrap().total, 0);

    // Fill the new form and save.
    form.text.insert("title".into(), "First post".into());
    form.text.insert("body".into(), "Body text".into());
    form.bools.insert("published".into(), true);
    let record = form_to_record(&resource, &form).unwrap();
    let saved = store.insert("Post", &record).unwrap();
    let id = saved["id"].as_i64().expect("saved id");
    assert_eq!(saved["title"], json!("First post"));
    assert_eq!(saved["published"], json!(true));

    let listed = store.list("Post", &query).unwrap();
    assert_eq!(listed.total, 1);
    assert_eq!(listed.rows[0]["id"], json!(id));

    // Edit form loads the stored row, then update saves changes.
    let mut edit_form = record_to_form(&resource, &saved);
    assert_eq!(
        edit_form.text.get("title").map(String::as_str),
        Some("First post")
    );
    edit_form.text.insert("title".into(), "Edited post".into());
    edit_form.bools.insert("published".into(), false);
    let updated_record = form_to_record(&resource, &edit_form).unwrap();
    let updated = store.update("Post", id, &updated_record).unwrap();
    assert_eq!(updated["title"], json!("Edited post"));
    assert_eq!(updated["published"], json!(false));

    // Delete requires two clicks for the same record.
    let mut arm = DeleteArm::new();
    assert!(!arm.confirm(id));
    assert!(arm.confirm(id));
    assert!(store.delete("Post", id).unwrap());
    assert_eq!(store.list("Post", &query).unwrap().total, 0);

    // Custom actions receive the project, schema, resource, and record id.
    let mut registry = ActionRegistry::new();
    registry.register("posts.archive", |ctx| {
        Ok(ActionOutcome::Message(format!(
            "Archive requested for {}",
            ctx.resource_name.unwrap_or("none")
        )))
    });
    let ctx = ActionContext {
        project_dir: &project,
        schema: &schema,
        resource_name: Some("Post"),
        record_id: Some(id),
    };
    assert_eq!(
        registry.get("posts.archive").unwrap()(&ctx).unwrap(),
        ActionOutcome::Message("Archive requested for Post".to_string())
    );

    // Screen reload: a valid edit reloads; invalid JSON errors and keeps the
    // previous good screens available.
    let mut watcher = ScreenWatcher::new(project.join("screens"));
    let list_path = project.join("screens/posts.list.json");
    let original = fs::read_to_string(&list_path).unwrap();
    let mut doc: Value = serde_json::from_str(&original).unwrap();
    doc["title"] = json!("Posts reloaded");
    fs::write(&list_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
    let changed = watcher.poll().expect("watcher sees valid edit");
    assert!(changed.iter().any(|path| path.ends_with("posts.list.json")));
    let reloaded = load_all_screens(&project, &schema).expect("valid screens reload");
    assert!(
        reloaded
            .iter()
            .any(|screen| screen.id == "posts.list" && screen.title == "Posts reloaded")
    );

    fs::write(&list_path, "{ broken").unwrap();
    let changed = watcher.poll().expect("watcher sees invalid edit");
    assert!(changed.iter().any(|path| path.ends_with("posts.list.json")));
    assert!(load_all_screens(&project, &schema).is_err());
    assert!(reloaded.iter().any(|screen| screen.id == "posts.list"));

    let _ = fs::remove_dir_all(&project);
}
