use std::fs;
use std::path::Path;

use railui_codegen::*;
use railui_core::{FieldType, load_all_screens, load_schema, validate_screen};
use tempfile::tempdir;

fn scaffold(root: &Path, name: &str) -> NewProjectOptions {
    let opts = NewProjectOptions {
        name: name.to_string(),
        dir: root.join(name),
        framework_root: std::path::PathBuf::from("../.."),
        self_contained: false,
    };
    scaffold_project(&opts).unwrap();
    opts
}

fn post_specs() -> Vec<String> {
    vec![
        "title:text:required:searchable".into(),
        "body:long_text:searchable".into(),
        "published:boolean:default=false".into(),
    ]
}

#[test]
fn scaffold_creates_expected_files_and_manifest_paths() {
    let tmp = tempdir().unwrap();
    let opts = scaffold(tmp.path(), "shop");
    let root = &opts.dir;
    for rel in [
        ".gitignore",
        "Cargo.toml",
        "README.md",
        "schema.json",
        "migrations/.gitkeep",
        "screens/.gitkeep",
        "src/main.rs",
        "src/actions.rs",
        "src/generated/mod.rs",
        "src/generated/models.rs",
    ] {
        assert!(root.join(rel).exists(), "missing {rel}");
    }
    let cargo = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"shop\""));
    assert!(cargo.contains("edition = \"2024\""));
    assert!(cargo.contains("railui-runtime = { path = \"../../crates/railui-runtime\" }"));
    let main = fs::read_to_string(root.join("src/main.rs")).unwrap();
    assert!(main.contains("mod actions;"));
    assert!(main.contains("mod generated;"));
    assert!(main.contains("run_project_default(registry)"));
    assert!(!main.contains("CARGO_MANIFEST_DIR"));
    let readme = fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains("RAILUI_PROJECT_DIR"));
    assert!(readme.contains("path dependency on the railui source checkout"));
    assert!(!readme.contains("are vendored under `vendor/railui/crates`"));
    assert!(!root.join("vendor").exists());
    let schema = load_schema(root).unwrap();
    assert!(schema.resources.is_empty());
}

#[test]
fn self_contained_scaffold_vendors_framework_crates() {
    let tmp = tempdir().unwrap();
    let opts = NewProjectOptions {
        name: "shop".into(),
        dir: tmp.path().join("shop"),
        framework_root: std::path::PathBuf::from("../.."),
        self_contained: true,
    };
    let report = scaffold_project(&opts).unwrap();
    let root = &opts.dir;
    for crate_name in ["railui-core", "railui-data", "railui-ui", "railui-runtime"] {
        let crate_root = root.join("vendor/railui/crates").join(crate_name);
        assert!(
            crate_root.join("Cargo.toml").is_file(),
            "missing vendored Cargo.toml for {crate_name}"
        );
        assert!(
            crate_root.join("src/lib.rs").is_file(),
            "missing vendored src/lib.rs for {crate_name}"
        );
    }
    let cargo = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(
        cargo.contains("railui-runtime = { path = \"vendor/railui/crates/railui-runtime\" }"),
        "{cargo}"
    );
    assert!(!cargo.contains("../.."), "{cargo}");
    let main = fs::read_to_string(root.join("src/main.rs")).unwrap();
    assert!(main.contains("run_project_default(registry)"));
    assert!(!main.contains("CARGO_MANIFEST_DIR"));
    let readme = fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains("vendor/railui/crates"));
    assert!(readme.contains("outside the railui source checkout"));
    assert!(readme.contains("crates.io dependencies"));
    assert!(
        report
            .created
            .contains(&root.join("vendor/railui/crates/railui-runtime/Cargo.toml")),
        "vendored files must be listed in the report"
    );
}

#[test]
fn self_contained_scaffold_reports_missing_framework_crate() {
    let tmp = tempdir().unwrap();
    let framework = tmp.path().join("framework");
    fs::create_dir_all(framework.join("crates/railui-other")).unwrap();
    let dir = tmp.path().join("shop");
    let err = scaffold_project(&NewProjectOptions {
        name: "shop".into(),
        dir: dir.clone(),
        framework_root: framework,
        self_contained: true,
    })
    .unwrap_err();
    match err {
        CodegenError::Io { path, message } => {
            assert!(path.ends_with("crates/railui-core"), "{}", path.display());
            assert!(message.contains("--vendor"), "{message}");
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert!(
        !dir.exists(),
        "target must not be created when a vendor source is missing"
    );
}

#[test]
fn scaffold_rejects_non_empty_target_without_writing() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("shop");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("keep.txt"), "keep").unwrap();
    let err = scaffold_project(&NewProjectOptions {
        name: "shop".into(),
        dir: dir.clone(),
        framework_root: "../..".into(),
        self_contained: false,
    })
    .unwrap_err();
    assert!(matches!(err, CodegenError::TargetNotEmpty(_)));
    assert_eq!(fs::read_to_string(dir.join("keep.txt")).unwrap(), "keep");
    assert!(!dir.join("Cargo.toml").exists());
}

#[test]
fn field_specs_parse_defaults_and_modifiers() {
    let fields = parse_field_specs(&[
        "title:text:required:unique:searchable:weight=4".into(),
        "body:long_text:searchable".into(),
        "published:boolean:default=false".into(),
        "views:integer:no_list:default=10".into(),
        "rating:float:default=1".into(),
        "at:datetime:default=\"2026-01-02T03:04:05Z\"".into(),
        "summary:text:searchable:weight=2.5:no_list".into(),
    ])
    .unwrap();
    assert_eq!(fields.len(), 7);
    assert!(fields[0].required && fields[0].unique && fields[0].searchable && fields[0].in_list);
    assert_eq!(fields[0].search_weight, 4.0);
    assert_eq!(fields[1].search_weight, 1.0);
    assert_eq!(fields[6].search_weight, 2.5);
    assert!(!fields[6].in_list);
    assert!(!fields[1].in_list);
    assert_eq!(fields[2].default, Some(serde_json::json!(false)));
    assert!(!fields[3].in_list);
    assert_eq!(fields[3].default, Some(serde_json::json!(10)));
    assert_eq!(fields[4].default, Some(serde_json::json!(1)));
    assert_eq!(
        fields[5].default,
        Some(serde_json::json!("2026-01-02T03:04:05Z"))
    );
}

#[test]
fn field_specs_reject_bad_input() {
    let err = parse_field_specs(&["title:number".into()]).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_SPEC"));

    let err = parse_field_specs(&["title:text:wat".into()]).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_SPEC"));

    let err = parse_field_specs(&["title:text:default=oops".into()]).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_SPEC"));

    let err = parse_field_specs(&["a:text".into(), "a:integer".into()]).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_DUPLICATE"));

    let err = parse_field_specs(&["n:integer:searchable".into()]).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_SEARCHABLE"));

    for spec in [
        "title:text:searchable:weight=zero",
        "title:text:searchable:weight=0",
        "title:text:searchable:weight=2:weight=3",
    ] {
        let err = parse_field_specs(&[spec.into()]).unwrap_err();
        assert!(
            err.iter().any(|e| e.code == "RAILUI_FIELD_SPEC"),
            "{spec}: {err:?}"
        );
    }
    let err = parse_field_specs(&["title:text:weight=2".into()]).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_SEARCH_WEIGHT"));

    let err = parse_field_specs(&["n:integer:default=\"x\"".into()]).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_DEFAULT"));

    let err = parse_field_specs(&[]).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELDS_EMPTY"));
}

#[test]
fn generate_resource_creates_schema_migration_screens_and_models() {
    let tmp = tempdir().unwrap();
    let opts = scaffold(tmp.path(), "shop");
    let root = &opts.dir;
    let resource = resource_from_specs("Post", None, &post_specs()).unwrap();
    assert_eq!(resource.table, "posts");
    let report = generate_resource(root, resource).unwrap();

    let migration = root.join("migrations/0001_create_posts.sql");
    assert!(migration.exists());
    for screen in ["posts.list", "posts.new", "posts.edit"] {
        assert!(root.join(format!("screens/{screen}.json")).exists());
    }
    assert!(report.created.contains(&migration));
    assert!(report.updated.contains(&root.join("schema.json")));

    let schema = load_schema(root).unwrap();
    let post = schema.resource("Post").unwrap();
    assert_eq!(post.fields.len(), 3);
    let screens = load_all_screens(root, &schema).unwrap();
    assert_eq!(screens.len(), 3);
    for screen in &screens {
        validate_screen(&schema, screen).unwrap();
    }

    let models = fs::read_to_string(root.join("src/generated/models.rs")).unwrap();
    assert!(models.starts_with(MODELS_HEADER));
    assert!(models.contains("pub struct Post {"));
    assert!(models.contains("    pub id: i64,"));
    assert!(models.contains("    pub title: String,"));
    assert!(models.contains("    pub body: Option<String>,"));
    assert!(models.contains("    pub published: Option<bool>,"));
    assert!(models.contains("    pub created_at: String,"));
    assert!(models.contains("    pub updated_at: String,"));

    let list: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("screens/posts.list.json")).unwrap())
            .unwrap();
    assert_eq!(list["id"], "posts.list");
    assert_eq!(list["kind"], "list");
    assert_eq!(list["title"], "Posts");
    let nodes = list["nodes"].as_array().unwrap();
    assert_eq!(nodes[0]["kind"], "search");
    assert_eq!(nodes[1]["kind"], "button");
    assert_eq!(nodes[2]["kind"], "table");
    assert_eq!(
        nodes[2]["columns"],
        serde_json::json!(["title", "published"])
    );
    let edit: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("screens/posts.edit.json")).unwrap())
            .unwrap();
    let edit_actions: Vec<&str> = edit["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "button")
        .map(|n| n["action"].as_str().unwrap())
        .collect();
    assert_eq!(edit_actions, vec!["save_record", "delete_record", "back"]);
}

#[test]
fn generate_resource_is_idempotent_safe_on_repeat_and_keeps_custom_screens() {
    let tmp = tempdir().unwrap();
    let opts = scaffold(tmp.path(), "shop");
    let root = &opts.dir;
    let post = resource_from_specs("Post", None, &post_specs()).unwrap();
    generate_resource(root, post.clone()).unwrap();

    let schema_before = fs::read_to_string(root.join("schema.json")).unwrap();
    let migration_before =
        fs::read_to_string(root.join("migrations/0001_create_posts.sql")).unwrap();
    let models_before = fs::read_to_string(root.join("src/generated/models.rs")).unwrap();
    let err = generate_resource(root, post.clone()).unwrap_err();
    match err {
        CodegenError::Validation(errors) => {
            assert!(errors.iter().any(|e| e.code == "RAILUI_RESOURCE_EXISTS"))
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(
        fs::read_to_string(root.join("schema.json")).unwrap(),
        schema_before
    );
    assert_eq!(
        fs::read_to_string(root.join("migrations/0001_create_posts.sql")).unwrap(),
        migration_before
    );
    assert_eq!(
        fs::read_to_string(root.join("src/generated/models.rs")).unwrap(),
        models_before
    );

    // Pre-create one screen for a new resource; generation must not overwrite it.
    let custom = fs::read_to_string(root.join("screens/posts.list.json"))
        .unwrap()
        .replace("Posts", "My custom posts");
    fs::write(root.join("screens/tags.list.json"), &custom).unwrap();
    let tag = resource_from_specs("Tag", None, &["name:text:required".into()]).unwrap();
    let report = generate_resource(root, tag).unwrap();
    assert!(
        report
            .skipped
            .contains(&root.join("screens/tags.list.json"))
    );
    assert_eq!(
        fs::read_to_string(root.join("screens/tags.list.json")).unwrap(),
        custom
    );
    assert!(root.join("screens/tags.new.json").exists());
    assert!(root.join("screens/tags.edit.json").exists());
    assert!(root.join("migrations/0002_create_tags.sql").exists());

    // Second model generation is byte-stable and reports skipped.
    let schema = load_schema(root).unwrap();
    let report = generate_models(root, &schema).unwrap();
    assert!(report.created.is_empty());
    assert!(report.updated.is_empty());
    assert_eq!(report.skipped.len(), 2);
}

#[test]
fn migration_sql_has_table_indexes_fts_and_triggers() {
    let specs: Vec<String> = [
        "title:text:required:unique:searchable:weight=4",
        "body:long_text:searchable",
        "published:boolean:default=false",
        "rank:integer:default=7",
        "score:float:default=1",
        "note:text:default=\"ok\"",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let mut fields = parse_field_specs(&specs).unwrap();
    fields[5].default = Some(serde_json::json!("it's ok"));
    let resource = railui_core::Resource {
        name: "Post".into(),
        table: "posts".into(),
        fields,
    };
    let sql = render_migration(&resource);
    assert!(sql.starts_with(MIGRATION_HEADER));
    assert!(sql.contains("CREATE TABLE \"posts\" ("));
    assert!(sql.contains("\"id\" INTEGER PRIMARY KEY AUTOINCREMENT"));
    assert!(sql.contains("\"title\" TEXT NOT NULL"));
    assert!(sql.contains("\"body\" TEXT"));
    assert!(sql.contains(
        "\"published\" INTEGER DEFAULT 0 CHECK (\"published\" IS NULL OR \"published\" IN (0,1))"
    ));
    assert!(sql.contains("\"rank\" INTEGER DEFAULT 7"));
    assert!(sql.contains("\"score\" REAL DEFAULT 1.0"));
    assert!(sql.contains("\"note\" TEXT DEFAULT 'it''s ok'"));
    assert!(
        sql.contains("CREATE UNIQUE INDEX \"railui_uq_posts_title\" ON \"posts\" (\"title\");")
    );
    assert!(sql.contains("CREATE VIRTUAL TABLE \"railui_fts_posts\" USING fts5("));
    assert!(sql.contains("  \"title\", \"body\","));
    assert!(sql.contains("content='posts', content_rowid='id',"));
    assert!(sql.contains("tokenize='unicode61 remove_diacritics 2'"));
    assert!(sql.contains("CREATE VIRTUAL TABLE \"railui_fts_posts_cjk\" USING fts5("));
    assert!(sql.contains("tokenize='trigram remove_diacritics 2'"));
    assert!(sql.contains("CREATE TRIGGER \"railui_ai_posts\" AFTER INSERT ON \"posts\""));
    assert!(sql.contains("CREATE TRIGGER \"railui_ad_posts\" AFTER DELETE ON \"posts\""));
    assert!(sql.contains("CREATE TRIGGER \"railui_au_posts\" AFTER UPDATE ON \"posts\""));
    assert!(sql.contains("INSERT INTO \"railui_fts_posts_cjk\"(rowid, \"title\", \"body\")"));
    assert!(sql.contains(
        "INSERT INTO \"railui_fts_posts_cjk\"(\"railui_fts_posts_cjk\", rowid, \"title\", \"body\")"
    ));
    assert!(sql.contains("VALUES ('delete', old.\"id\", old.\"title\", old.\"body\");"));
    assert!(sql.ends_with("END;\n"));

    // Unique nullable field still gets an index (1.0 decision).
    let resource = railui_core::Resource {
        name: "Tag".into(),
        table: "tags".into(),
        fields: parse_field_specs(&["slug:text:unique".to_string()]).unwrap(),
    };
    let sql = render_migration(&resource);
    assert!(sql.contains("CREATE UNIQUE INDEX \"railui_uq_tags_slug\" ON \"tags\" (\"slug\");"));
    assert!(!sql.contains("fts5"));
    assert!(!sql.contains("TRIGGER"));
}

#[test]
fn models_render_types_and_are_deterministic() {
    let tmp = tempdir().unwrap();
    let opts = scaffold(tmp.path(), "shop");
    let root = &opts.dir;
    let fields = parse_field_specs(&[
        "title:text:required".into(),
        "body:long_text".into(),
        "views:integer:default=0".into(),
        "rating:float".into(),
        "ok:boolean:required:default=true".into(),
        "when:datetime:required".into(),
    ])
    .unwrap();
    let resource = railui_core::Resource {
        name: "Item".into(),
        table: "items".into(),
        fields,
    };
    generate_resource(root, resource).unwrap();
    let schema = load_schema(root).unwrap();
    let a = render_models(&schema);
    let b = render_models(&schema);
    assert_eq!(a, b);
    assert!(a.contains("    pub title: String,"));
    assert!(a.contains("    pub body: Option<String>,"));
    assert!(a.contains("    pub views: Option<i64>,"));
    assert!(a.contains("    pub rating: Option<f64>,"));
    assert!(a.contains("    pub ok: bool,"));
    assert!(a.contains("    pub when: String,"));
    assert!(a.contains("pub struct Item {"));
    assert!(fs::read_to_string(root.join("src/generated/models.rs")).unwrap() == a);
    assert_eq!(
        schema.resource("Item").unwrap().field("when").unwrap().ty,
        FieldType::DateTime
    );
}

fn validation_codes(err: CodegenError) -> Vec<String> {
    match err {
        CodegenError::Validation(errors) => errors.into_iter().map(|e| e.code).collect(),
        other => panic!("unexpected codegen error: {other:?}"),
    }
}

#[test]
fn alter_resource_adds_fields_updates_search_and_preserves_screens() {
    let tmp = tempdir().unwrap();
    let opts = scaffold(tmp.path(), "shop");
    let root = &opts.dir;
    generate_resource(
        root,
        resource_from_specs("Post", None, &post_specs()).unwrap(),
    )
    .unwrap();

    // A custom label and a custom screen must survive an alter.
    let mut schema = load_schema(root).unwrap();
    schema.resources[0].fields[0].label = Some("Post title".into());
    railui_core::save_schema(root, &schema).unwrap();
    let screen_path = root.join("screens/posts.list.json");
    let screen_before = fs::read_to_string(&screen_path)
        .unwrap()
        .replace("\"title\": \"Posts\"", "\"title\": \"My custom list\"");
    fs::write(&screen_path, &screen_before).unwrap();

    let specs: Vec<String> = [
        "title:text:required:searchable",
        "body:long_text:searchable",
        "published:boolean:default=false",
        "summary:text:searchable",
        "rank:integer:default=3",
        "slug:text:unique",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let resource = resource_from_specs("Post", None, &specs).unwrap();
    let report = alter_resource(root, resource.clone()).unwrap();

    let migration_path = root.join("migrations/0002_alter_posts.sql");
    assert!(report.created.contains(&migration_path));
    assert!(!root.join("migrations/0002_create_posts.sql").exists());
    let sql = fs::read_to_string(&migration_path).unwrap();
    assert!(sql.contains("ALTER TABLE \"posts\" ADD COLUMN \"summary\" TEXT;"));
    assert!(sql.contains("ALTER TABLE \"posts\" ADD COLUMN \"rank\" INTEGER DEFAULT 3;"));
    assert!(sql.contains("ALTER TABLE \"posts\" ADD COLUMN \"slug\" TEXT;"));
    assert!(sql.contains("CREATE UNIQUE INDEX \"railui_uq_posts_slug\" ON \"posts\" (\"slug\");"));
    assert!(sql.contains("DROP TRIGGER IF EXISTS \"railui_ai_posts\";"));
    assert!(sql.contains("DROP TABLE IF EXISTS \"railui_fts_posts\";"));
    assert!(sql.contains("DROP TABLE IF EXISTS \"railui_fts_posts_cjk\";"));
    assert!(sql.contains("\"title\", \"body\", \"summary\""));
    assert!(
        sql.contains("INSERT INTO \"railui_fts_posts\"(\"railui_fts_posts\") VALUES ('rebuild');")
    );
    assert!(sql.contains(
        "INSERT INTO \"railui_fts_posts_cjk\"(\"railui_fts_posts_cjk\") VALUES ('rebuild');"
    ));
    assert!(!sql.contains("CREATE TABLE \"posts\""));

    let schema = load_schema(root).unwrap();
    let post = schema.resource("Post").unwrap();
    assert_eq!(post.fields.len(), 6);
    assert_eq!(
        post.field("title").unwrap().label.as_deref(),
        Some("Post title")
    );
    assert_eq!(post.field("summary").unwrap().searchable, true);
    assert_eq!(post.field("slug").unwrap().unique, true);
    let models = fs::read_to_string(root.join("src/generated/models.rs")).unwrap();
    assert!(models.contains("    pub summary: Option<String>,"));
    assert!(models.contains("    pub rank: Option<i64>,"));
    assert!(models.contains("    pub slug: Option<String>,"));
    assert_eq!(fs::read_to_string(&screen_path).unwrap(), screen_before);
    assert_eq!(
        load_all_screens(root, &schema).unwrap().len(),
        3,
        "existing screens stay valid and are kept"
    );

    // Repeating the same alter writes no migration and no changed files.
    let report = alter_resource(root, resource).unwrap();
    assert!(report.created.is_empty());
    assert!(report.updated.is_empty());
    let migrations: Vec<String> = fs::read_dir(root.join("migrations"))
        .unwrap()
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.ends_with(".sql").then_some(name)
        })
        .collect();
    assert_eq!(migrations.len(), 2);
}

#[test]
fn alter_resource_updates_unique_and_searchable_metadata() {
    let tmp = tempdir().unwrap();
    let opts = scaffold(tmp.path(), "shop");
    let root = &opts.dir;
    let specs: Vec<String> = [
        "title:text:required:searchable",
        "body:long_text:searchable",
        "published:boolean:default=false",
        "slug:text:unique",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    generate_resource(root, resource_from_specs("Post", None, &specs).unwrap()).unwrap();

    // Drop the unique index, stop indexing body, and hide title from list default.
    let altered: Vec<String> = [
        "title:text:required:searchable:no_list",
        "body:long_text",
        "published:boolean:default=false",
        "slug:text",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let resource = resource_from_specs("Post", None, &altered).unwrap();
    alter_resource(root, resource.clone()).unwrap();
    let sql = fs::read_to_string(root.join("migrations/0002_alter_posts.sql")).unwrap();
    assert!(sql.contains("DROP INDEX IF EXISTS \"railui_uq_posts_slug\";"));
    assert!(sql.contains("DROP TABLE IF EXISTS \"railui_fts_posts\";"));
    assert!(sql.contains("  \"title\",\n"));
    assert!(!sql.contains("  \"title\", \"body\""));
    assert!(sql.contains("VALUES ('rebuild');"));
    assert!(!sql.contains("ALTER TABLE"));
    let schema = load_schema(root).unwrap();
    let post = schema.resource("Post").unwrap();
    assert!(!post.field("title").unwrap().in_list);
    assert!(!post.field("slug").unwrap().unique);
    assert!(!post.field("body").unwrap().searchable);

    // Removing every searchable field drops the FTS table and triggers.
    let no_search: Vec<String> = [
        "title:text:required",
        "body:long_text",
        "published:boolean:default=false",
        "slug:text",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    alter_resource(root, resource_from_specs("Post", None, &no_search).unwrap()).unwrap();
    let sql = fs::read_to_string(root.join("migrations/0003_alter_posts.sql")).unwrap();
    assert!(sql.contains("DROP TRIGGER IF EXISTS \"railui_ai_posts\";"));
    assert!(sql.contains("DROP TABLE IF EXISTS \"railui_fts_posts\";"));
    assert!(sql.contains("DROP TABLE IF EXISTS \"railui_fts_posts_cjk\";"));
    assert!(!sql.contains("CREATE VIRTUAL TABLE"));
}

#[test]
fn alter_preserves_or_updates_search_weight_without_rebuilding_fts() {
    let tmp = tempdir().unwrap();
    let opts = scaffold(tmp.path(), "shop");
    let root = &opts.dir;
    generate_resource(
        root,
        resource_from_specs("Post", None, &post_specs()).unwrap(),
    )
    .unwrap();

    let mut schema = load_schema(root).unwrap();
    schema.resources[0].fields[0].search_weight = 5.0;
    railui_core::save_schema(root, &schema).unwrap();

    // CLI specs do not carry the stored weight unless weight= is supplied.
    let alter_resource_specs = resource_from_specs("Post", None, &post_specs()).unwrap();
    let report = alter_resource(root, alter_resource_specs).unwrap();
    assert!(report.created.is_empty(), "{report:?}");
    let schema = load_schema(root).unwrap();
    assert_eq!(
        schema
            .resource("Post")
            .unwrap()
            .field("title")
            .unwrap()
            .search_weight,
        5.0
    );
    let migrations: Vec<String> = fs::read_dir(root.join("migrations"))
        .unwrap()
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.ends_with(".sql").then_some(name)
        })
        .collect();
    assert_eq!(migrations.len(), 1);

    let weighted_specs: Vec<String> = [
        "title:text:required:searchable:weight=2.5".to_string(),
        "body:long_text:searchable".to_string(),
        "published:boolean:default=false".to_string(),
    ]
    .into_iter()
    .collect();
    let report = alter_resource(
        root,
        resource_from_specs("Post", None, &weighted_specs).unwrap(),
    )
    .unwrap();
    assert!(report.created.is_empty(), "{report:?}");
    assert_eq!(
        load_schema(root)
            .unwrap()
            .resource("Post")
            .unwrap()
            .field("title")
            .unwrap()
            .search_weight,
        2.5
    );
    assert_eq!(fs::read_dir(root.join("migrations")).unwrap().count(), 2);

    // An explicit :weight=1 resets the stored weight without a migration.
    let reset_specs: Vec<String> = [
        "title:text:required:searchable:weight=1".to_string(),
        "body:long_text:searchable".to_string(),
        "published:boolean:default=false".to_string(),
    ]
    .into_iter()
    .collect();
    let (resource, explicit_weights) =
        resource_from_specs_with_weights("Post", None, &reset_specs).unwrap();
    assert!(explicit_weights.contains("title"));
    let report = alter_resource_with_weights(root, resource, &explicit_weights).unwrap();
    assert!(report.created.is_empty(), "{report:?}");
    assert_eq!(
        load_schema(root)
            .unwrap()
            .resource("Post")
            .unwrap()
            .field("title")
            .unwrap()
            .search_weight,
        1.0
    );
    assert_eq!(fs::read_dir(root.join("migrations")).unwrap().count(), 2);

    // Removing searchable resets the field's weight to the default and drops
    // both FTS indexes.
    let plain_specs: Vec<String> = [
        "title:text:required".to_string(),
        "body:long_text".to_string(),
        "published:boolean:default=false".to_string(),
    ]
    .into_iter()
    .collect();
    let report = alter_resource(
        root,
        resource_from_specs("Post", None, &plain_specs).unwrap(),
    )
    .unwrap();
    assert!(
        report
            .created
            .iter()
            .any(|path| path.ends_with("0002_alter_posts.sql"))
    );
    let schema = load_schema(root).unwrap();
    assert_eq!(
        schema
            .resource("Post")
            .unwrap()
            .field("title")
            .unwrap()
            .search_weight,
        1.0
    );
    let sql = fs::read_to_string(root.join("migrations/0002_alter_posts.sql")).unwrap();
    assert!(sql.contains("DROP TABLE IF EXISTS \"railui_fts_posts_cjk\";"));
    assert!(!sql.contains("CREATE VIRTUAL TABLE"));
}

#[test]
fn alter_resource_rejects_destructive_or_storage_changes_without_writing() {
    let tmp = tempdir().unwrap();
    let opts = scaffold(tmp.path(), "shop");
    let root = &opts.dir;
    generate_resource(
        root,
        resource_from_specs("Post", None, &post_specs()).unwrap(),
    )
    .unwrap();
    let schema_before = fs::read(root.join("schema.json")).unwrap();
    let migrations_before = fs::read_dir(root.join("migrations")).unwrap().count();

    let cases: Vec<(Vec<String>, &str)> = vec![
        (
            vec!["title:text:required:searchable".into()],
            "RAILUI_ALTER_DROP_FIELD",
        ),
        (
            vec![
                "title:long_text:required:searchable".into(),
                "body:long_text:searchable".into(),
                "published:boolean:default=false".into(),
            ],
            "RAILUI_ALTER_UNSUPPORTED_FIELD",
        ),
        (
            vec![
                "title:text:required:searchable".into(),
                "body:long_text:searchable".into(),
                "published:boolean:default=true".into(),
            ],
            "RAILUI_ALTER_UNSUPPORTED_FIELD",
        ),
        (
            [post_specs(), vec!["summary:text:required".into()]].concat(),
            "RAILUI_ALTER_REQUIRED_DEFAULT",
        ),
        (
            [post_specs(), vec!["code:text:unique:default=\"x\"".into()]].concat(),
            "RAILUI_ALTER_UNIQUE_DEFAULT",
        ),
        (
            [
                post_specs(),
                vec!["code:text:required:unique:default=\"x\"".into()],
            ]
            .concat(),
            "RAILUI_ALTER_UNIQUE_DEFAULT",
        ),
    ];
    for (specs, code) in cases {
        let err =
            alter_resource(root, resource_from_specs("Post", None, &specs).unwrap()).unwrap_err();
        assert!(
            validation_codes(err).contains(&code.to_string()),
            "expected {code} for specs {specs:?}"
        );
    }

    let unknown = alter_resource(
        root,
        resource_from_specs("Tag", None, &["name:text:required".into()]).unwrap(),
    )
    .unwrap_err();
    assert!(validation_codes(unknown).contains(&"RAILUI_RESOURCE_NOT_FOUND".to_string()));

    let table_change = alter_resource(
        root,
        resource_from_specs("Post", Some("articles"), &post_specs()).unwrap(),
    )
    .unwrap_err();
    assert!(validation_codes(table_change).contains(&"RAILUI_TABLE_IMMUTABLE".to_string()));

    assert_eq!(fs::read(root.join("schema.json")).unwrap(), schema_before);
    assert_eq!(
        fs::read_dir(root.join("migrations")).unwrap().count(),
        migrations_before
    );
}

#[test]
fn custom_table_override_is_reported_by_resource_from_specs() {
    let resource = resource_from_specs(
        "Category",
        Some("categories"),
        &["name:text:required".into()],
    )
    .unwrap();
    assert_eq!(resource.table, "categories");
    assert_eq!(default_table_for("Post"), "posts");
}
