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
