use std::fs;

use railui_core::*;

const SCHEMA: &str = r#"{
  "version": 1,
  "resources": [
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        { "name": "title", "type": "text", "required": true, "searchable": true },
        { "name": "body", "type": "long_text", "searchable": true },
        { "name": "published", "type": "boolean", "default": false }
      ]
    }
  ]
}"#;

#[test]
fn schema_defaults_follow_field_type() {
    let schema = Schema::from_json_str(SCHEMA).unwrap();
    let post = schema.resource("Post").unwrap();
    assert!(post.field("title").unwrap().in_list);
    assert!(!post.field("body").unwrap().in_list);
    assert!(post.field("published").unwrap().in_list);
    assert_eq!(post.field("body").unwrap().display_label(), "Body");
}

#[test]
fn soft_delete_serialization_defaults_and_reserved_fields() {
    let schema = Schema::from_json_str(SCHEMA).unwrap();
    assert!(!schema.resource("Post").unwrap().soft_delete);
    let dumped = schema.to_json_pretty().unwrap();
    assert!(!dumped.contains("soft_delete"), "{dumped}");

    let soft = SCHEMA.replace(
        "\"table\": \"posts\",",
        "\"table\": \"posts\", \"soft_delete\": true,",
    );
    let schema = Schema::from_json_str(&soft).unwrap();
    assert!(schema.resource("Post").unwrap().soft_delete);
    let dumped = schema.to_json_pretty().unwrap();
    assert!(dumped.contains("\"soft_delete\": true"), "{dumped}");
    assert_eq!(Schema::from_json_str(&dumped).unwrap(), schema);

    for name in ["deleted_at", "restored_at"] {
        let json = format!(
            r#"{{"version":1,"resources":[{{"name":"Post","table":"posts","fields":[{{"name":"{name}","type":"text"}}]}}]}}"#
        );
        let err = Schema::from_json_str(&json).unwrap_err();
        assert!(
            err.iter().any(|e| e.code == "RAILUI_FIELD_RESERVED"),
            "{name}: {err:?}"
        );
    }
    assert!(railui_core::schema::SYSTEM_FIELDS.contains(&"deleted_at"));
    assert!(railui_core::schema::SYSTEM_FIELDS.contains(&"restored_at"));
}

#[test]
fn schema_roundtrip_is_deterministic() {
    let schema = Schema::from_json_str(SCHEMA).unwrap();
    let a = schema.to_json_pretty().unwrap();
    let b = schema.to_json_pretty().unwrap();
    assert_eq!(a, b);
    assert!(a.ends_with('\n'));
    assert_eq!(Schema::from_json_str(&a).unwrap(), schema);
}

#[test]
fn schema_rejects_bad_input() {
    let err = Schema::from_json_str(
        r#"{"version":1,"resources":[{"name":"post","table":"posts","fields":[{"name":"id","type":"text"}]}]}"#,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_RESOURCE_NAME"));
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_RESERVED"));

    let err = Schema::from_json_str(
        r#"{"version":1,"resources":[{"name":"Post","table":"posts","fields":[{"name":"n","type":"integer","searchable":true,"default":"x"}]}]}"#,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_SEARCHABLE"));
    assert!(err.iter().any(|e| e.code == "RAILUI_FIELD_DEFAULT"));
}

#[test]
fn search_weights_default_roundtrip_and_validate() {
    let default_schema = Schema::from_json_str(SCHEMA).unwrap();
    assert_eq!(
        default_schema
            .resource("Post")
            .unwrap()
            .field("title")
            .unwrap()
            .search_weight,
        1.0
    );
    assert!(
        !default_schema
            .to_json_pretty()
            .unwrap()
            .contains("search_weight")
    );

    let weighted = SCHEMA.replace(
        "\"name\": \"title\", \"type\": \"text\", \"required\": true, \"searchable\": true",
        "\"name\": \"title\", \"type\": \"text\", \"required\": true, \"searchable\": true, \"search_weight\": 4",
    );
    let schema = Schema::from_json_str(&weighted).unwrap();
    assert_eq!(
        schema
            .resource("Post")
            .unwrap()
            .field("title")
            .unwrap()
            .search_weight,
        4.0
    );
    let dumped = schema.to_json_pretty().unwrap();
    assert!(dumped.contains("\"search_weight\": 4.0"), "{dumped}");
    assert_eq!(Schema::from_json_str(&dumped).unwrap(), schema);

    for bad in [
        r#"{"version":1,"resources":[{"name":"Post","table":"posts","fields":[{"name":"title","type":"text","searchable":true,"search_weight":0}]}]}"#,
        r#"{"version":1,"resources":[{"name":"Post","table":"posts","fields":[{"name":"title","type":"text","searchable":true,"search_weight":-2}]}]}"#,
        r#"{"version":1,"resources":[{"name":"Post","table":"posts","fields":[{"name":"title","type":"text","search_weight":2}]}]}"#,
    ] {
        let err = Schema::from_json_str(bad).unwrap_err();
        assert!(
            err.iter().any(|e| e.code == "RAILUI_FIELD_SEARCH_WEIGHT"),
            "{err:?}"
        );
    }
}

#[test]
fn relations_validate_resolve_and_roundtrip() {
    let schema = Schema::from_json_str(
        r#"{
          "version": 1,
          "resources": [
            {
              "name": "Author",
              "table": "authors",
              "fields": [
                { "name": "name", "type": "text", "required": true },
                { "name": "email", "type": "text" },
                { "name": "age", "type": "integer" }
              ]
            },
            {
              "name": "Post",
              "table": "posts",
              "fields": [
                { "name": "title", "type": "text", "required": true },
                { "name": "author", "type": "integer", "references": "Author" },
                { "name": "editor", "type": "integer", "references": "Author", "display_field": "email" }
              ]
            }
          ]
        }"#,
    )
    .unwrap();
    let post = schema.resource("Post").unwrap();
    let author = post.field("author").unwrap();
    let editor = post.field("editor").unwrap();
    let author_target = schema.relation_target(author).expect("default target");
    assert_eq!(author_target.0.name, "Author");
    assert_eq!(author_target.1.name, "name");
    let editor_target = schema.relation_target(editor).expect("explicit target");
    assert_eq!(editor_target.1.name, "email");
    assert_eq!(relation_display_key("author"), "railui_display_author");

    let dumped = schema.to_json_pretty().unwrap();
    assert!(dumped.contains("\"references\": \"Author\""));
    assert!(dumped.contains("\"display_field\": \"email\""));
    assert_eq!(Schema::from_json_str(&dumped).unwrap(), schema);

    let invalid = [
        r#"{"version":1,"resources":[{"name":"Post","table":"posts","fields":[{"name":"author","type":"text","references":"Author"}]}]}"#,
        r#"{"version":1,"resources":[{"name":"Post","table":"posts","fields":[{"name":"author","type":"integer","display_field":"name"}]}]}"#,
        r#"{"version":1,"resources":[{"name":"Post","table":"posts","fields":[{"name":"author","type":"integer","references":"Missing"}]}]}"#,
        r#"{"version":1,"resources":[{"name":"Author","table":"authors","fields":[{"name":"name","type":"text"}]},{"name":"Post","table":"posts","fields":[{"name":"author","type":"integer","references":"Author","display_field":"nope"}]}]}"#,
        r#"{"version":1,"resources":[{"name":"Author","table":"authors","fields":[{"name":"age","type":"integer"}]},{"name":"Post","table":"posts","fields":[{"name":"author","type":"integer","references":"Author"}]}]}"#,
        r#"{"version":1,"resources":[{"name":"Author","table":"authors","fields":[{"name":"name","type":"text"},{"name":"age","type":"integer"}]},{"name":"Post","table":"posts","fields":[{"name":"author","type":"integer","references":"Author","display_field":"age"}]}]}"#,
    ];
    for bad in invalid {
        let err = Schema::from_json_str(bad).unwrap_err();
        assert!(
            err.iter().any(|e| e.code == "RAILUI_FIELD_REFERENCES"),
            "{bad}: {err:?}"
        );
    }

    let local_only = Schema::from_json_str(
        r#"{"version":1,"resources":[{"name":"Post","table":"posts","fields":[{"name":"author","type":"integer","references":"Future"}]}]}"#,
    );
    assert!(
        local_only.is_err(),
        "full validation rejects unknown target"
    );
    assert!(
        validate_schema_local(&Schema {
            version: 1,
            resources: vec![Resource {
                name: "Post".into(),
                table: "posts".into(),
                fields: parse_relation_fields(),
                soft_delete: false,
            }],
        })
        .is_ok()
    );
}

fn parse_relation_fields() -> Vec<Field> {
    vec![Field {
        name: "author".into(),
        ty: FieldType::Integer,
        required: false,
        unique: false,
        searchable: false,
        in_list: true,
        search_weight: 1.0,
        references: Some("Future".into()),
        display_field: None,
        label: None,
        default: None,
    }]
}

#[test]
fn screen_roundtrip_and_validation() {
    let schema = Schema::from_json_str(SCHEMA).unwrap();
    let json = r#"{
      "version": 1,
      "id": "posts.list",
      "kind": "list",
      "resource": "Post",
      "title": "Posts",
      "grid": { "cols": 24, "row_height": 32 },
      "nodes": [
        { "id": "search-1", "kind": "search", "rect": { "x": 1, "y": 0, "w": 8, "h": 2 }, "placeholder": "Search posts" },
        { "id": "table-1", "kind": "table", "rect": { "x": 1, "y": 3, "w": 22, "h": 14 }, "columns": ["title", "published"] }
      ]
    }"#;
    let screen = ScreenDoc::from_json_str(json).unwrap();
    validate_screen(&schema, &screen).unwrap();
    let dumped = screen.to_json_pretty().unwrap();
    assert_eq!(ScreenDoc::from_json_str(&dumped).unwrap(), screen);

    let bad = ScreenDoc::from_json_str(&json.replace("posts.list", "post.list")).unwrap();
    let err = validate_screen(&schema, &bad).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_SCREEN_ID"));
}

#[test]
fn screen_rejects_bad_shapes() {
    let schema = Schema::from_json_str(SCHEMA).unwrap();
    let missing_save = ScreenDoc::from_json_str(
        r#"{
      "version":1,"id":"posts.new","kind":"new","resource":"Post","title":"New Post",
      "grid":{"cols":24,"row_height":32},
      "nodes":[{"id":"field-1","kind":"field","rect":{"x":1,"y":2,"w":8,"h":2},"field":"title"}]
    }"#,
    )
    .unwrap_err();
    assert!(
        missing_save
            .iter()
            .any(|e| e.code == "RAILUI_SCREEN_NO_SAVE")
    );

    let mut unknown = ScreenDoc::from_json_str(
        r#"{
      "version":1,"id":"posts.list","kind":"list","resource":"Post","title":"Posts",
      "grid":{"cols":24,"row_height":32},
      "nodes":[
        {"id":"table-1","kind":"table","rect":{"x":1,"y":3,"w":22,"h":14},"columns":["title"]}
      ]
    }"#,
    )
    .unwrap();
    if let NodeBody::Table { columns } = &mut unknown.nodes[0].body {
        *columns = Some(vec!["nope".into()]);
    }
    let err = validate_screen(&schema, &unknown).unwrap_err();
    assert!(err.iter().any(|e| e.code == "RAILUI_NODE_COLUMNS"));
}

#[test]
fn grid_clamp_enforces_minimum_and_bounds() {
    let r = clamp_rect(Rect::new(-4, -2, 1, 1), NodeKind::Table, COLS);
    assert_eq!(r, Rect::new(0, 0, 8, 4));

    let r = clamp_rect(Rect::new(20, 5, 10, 3), NodeKind::Table, COLS);
    assert_eq!(r, Rect::new(14, 5, 10, 4));
}

#[test]
fn grid_math_expected() {
    let r = clamp_rect_to(Rect::new(30, 130, 5, 5), NodeKind::Button, COLS, MAX_ROWS);
    assert_eq!(r.x + r.w, COLS);
    assert_eq!(r.y + r.h, MAX_ROWS);
    assert!(r.w >= 3 && r.h >= 2);
}

#[test]
fn example_shop_project_loads_and_validates() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root");
    let project = root.join("examples/shop");
    let schema = load_schema(&project).expect("example schema loads");
    assert_eq!(schema.resources.len(), 1);
    let post = schema.resource("Post").expect("Post resource");
    assert_eq!(post.table, "posts");
    assert!(post.has_searchable_fields());

    let screens = load_all_screens(&project, &schema).expect("example screens load");
    let ids: Vec<&str> = screens.iter().map(|screen| screen.id.as_str()).collect();
    assert_eq!(ids, ["posts.edit", "posts.list", "posts.new"]);
}

#[test]
fn write_atomic_creates_parents_and_leaves_no_temp_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/screens.json");
    write_atomic(&path, b"first").unwrap();
    write_atomic(&path, b"second").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"second");

    let names: Vec<String> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["screens.json"]);
}

#[test]
fn loaders_report_file_context_and_reject_mismatched_ids() {
    let dir = tempfile::tempdir().unwrap();
    let missing = load_schema(dir.path()).unwrap_err();
    assert!(missing.iter().any(|error| error.code == "RAILUI_SCHEMA_IO"));

    let project = dir.path();
    fs::write(project.join("schema.json"), SCHEMA).unwrap();
    fs::create_dir_all(project.join("screens")).unwrap();
    fs::write(
        project.join("screens/posts.list.json"),
        r#"{
          "version": 1,
          "id": "post.list",
          "kind": "list",
          "resource": "Post",
          "title": "Posts",
          "grid": { "cols": 24, "row_height": 32 },
          "nodes": [
            { "id": "table-1", "kind": "table", "rect": { "x": 1, "y": 3, "w": 22, "h": 14 }, "columns": ["title"] }
          ]
        }"#,
    )
    .unwrap();
    let schema = load_schema(project).unwrap();
    let errors = load_all_screens(project, &schema).unwrap_err();
    assert!(errors.iter().any(|error| error.code == "RAILUI_SCREEN_ID"));
    assert!(
        errors.iter().all(|error| error.path.contains("screens")),
        "error paths should point at the screen file: {errors:?}"
    );
}
