//! Pure runtime tests for relation display helpers and error mapping.

use railui_core::{Field, Resource, Schema};
use railui_data::{DataError, FieldError, FieldErrorCode, Record};
use railui_runtime::{
    blank_form, display_record_value, form_to_record, map_data_error, record_to_form,
};
use serde_json::{Value, json};

const SCHEMA: &str = r#"{
  "version": 1,
  "resources": [
    {
      "name": "Author",
      "table": "authors",
      "fields": [
        { "name": "name", "type": "text", "required": true }
      ]
    },
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        { "name": "title", "type": "text", "required": true },
        { "name": "author", "type": "integer", "references": "Author" }
      ]
    }
  ]
}"#;

fn schema() -> Schema {
    Schema::from_json_str(SCHEMA).expect("relation schema loads")
}

fn post() -> Resource {
    schema().resource("Post").expect("Post resource").clone()
}

fn field(resource: &Resource, name: &str) -> Field {
    resource.field(name).expect("field exists").clone()
}

#[test]
fn relation_display_uses_joined_value_then_id_fallback_then_dash() {
    let post = post();
    let author = field(&post, "author");
    let title = field(&post, "title");
    let mut record: Record = json!({
        "title": "Hello",
        "author": 3,
        "railui_display_author": "Ada Lovelace"
    })
    .as_object()
    .unwrap()
    .clone();

    assert_eq!(display_record_value(&author, &record), "Ada Lovelace");
    assert_eq!(display_record_value(&title, &record), "Hello");

    record.remove("railui_display_author");
    assert_eq!(display_record_value(&author, &record), "#3");

    record.insert("railui_display_author".into(), Value::Null);
    assert_eq!(display_record_value(&author, &record), "#3");

    record.insert("railui_display_author".into(), json!("   "));
    assert_eq!(display_record_value(&author, &record), "#3");

    record.insert("railui_display_author".into(), Value::Null);
    record.insert("author".into(), Value::Null);
    assert_eq!(display_record_value(&author, &record), "—");
}

#[test]
fn forms_keep_relation_id_as_integer_and_text() {
    let post = post();
    let mut form = blank_form(&post);
    form.text.insert("title".into(), "Hello".into());
    form.text.insert("author".into(), "3".into());

    let record = form_to_record(&post, &form).expect("form converts");
    assert_eq!(record["title"], json!("Hello"));
    assert_eq!(record["author"], json!(3));

    let loaded = record_to_form(&post, &record);
    assert_eq!(loaded.text.get("author").map(String::as_str), Some("3"));
}

#[test]
fn relation_errors_map_to_form_and_banner_messages() {
    let missing = "Author must reference an existing Author (Author #99 was not found)";
    let ui = map_data_error(DataError::Validation(vec![FieldError {
        field: "author".into(),
        code: FieldErrorCode::MissingReference,
        message: missing.into(),
    }]));
    assert_eq!(ui.message, "Please fix the highlighted fields.");
    assert_eq!(ui.fields.get("author").map(String::as_str), Some(missing));

    let ui = map_data_error(DataError::ReferenceInUse {
        resource: "Author".into(),
        id: 1,
        by_resource: "Post".into(),
        by_field: "author".into(),
    });
    assert!(
        ui.message.contains("referenced by Post.author"),
        "{}",
        ui.message
    );
    assert!(ui.fields.is_empty());
}
