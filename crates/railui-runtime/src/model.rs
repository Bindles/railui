use std::collections::BTreeMap;

use railui_core::{Field, FieldType, Resource, relation_display_key};
use railui_data::{FieldError, FieldErrorCode, Record};
use serde_json::{Map, Number, Value};

/// Text and boolean values currently held by a form.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormValues {
    pub text: BTreeMap<String, String>,
    pub bools: BTreeMap<String, bool>,
}

fn default_as_text(field: &Field) -> String {
    let Some(default) = &field.default else {
        return String::new();
    };
    match field.ty {
        FieldType::Text | FieldType::LongText | FieldType::DateTime => {
            default.as_str().unwrap_or_default().to_string()
        }
        FieldType::Integer => default.as_i64().map(|n| n.to_string()).unwrap_or_default(),
        FieldType::Float => default.as_f64().map(|n| n.to_string()).unwrap_or_default(),
        FieldType::Boolean => String::new(),
    }
}

fn value_as_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(value)) => value.to_string(),
        Some(other) => other.to_string(),
    }
}

/// Values shown when a New form opens: schema defaults or empty/false.
pub fn blank_form(resource: &Resource) -> FormValues {
    let mut values = FormValues::default();
    for field in &resource.fields {
        match field.ty {
            FieldType::Boolean => {
                values.bools.insert(
                    field.name.clone(),
                    field
                        .default
                        .as_ref()
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                );
            }
            _ => {
                values
                    .text
                    .insert(field.name.clone(), default_as_text(field));
            }
        }
    }
    values
}

/// Values shown when an Edit form opens from a stored record.
pub fn record_to_form(resource: &Resource, record: &Record) -> FormValues {
    let mut values = FormValues::default();
    for field in &resource.fields {
        if field.ty == FieldType::Boolean {
            values.bools.insert(
                field.name.clone(),
                record
                    .get(&field.name)
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            );
        } else {
            values
                .text
                .insert(field.name.clone(), value_as_text(record.get(&field.name)));
        }
    }
    values
}

fn required_error(field: &Field) -> FieldError {
    FieldError {
        field: field.name.clone(),
        code: FieldErrorCode::Required,
        message: format!("{} is required", field.display_label()),
    }
}

fn wrong_type(field: &Field, message: impl Into<String>) -> FieldError {
    FieldError {
        field: field.name.clone(),
        code: FieldErrorCode::WrongType,
        message: message.into(),
    }
}

/// Convert form text and booleans into a Record with all editable fields.
/// Empty optional text becomes JSON null. Required/type/unique checks that
/// need schema context stay in `railui-data`.
pub fn form_to_record(resource: &Resource, form: &FormValues) -> Result<Record, Vec<FieldError>> {
    let mut record = Map::new();
    let mut errors = Vec::new();

    for field in &resource.fields {
        match field.ty {
            FieldType::Boolean => {
                let value = form.bools.get(&field.name).copied().unwrap_or(false);
                record.insert(field.name.clone(), Value::Bool(value));
            }
            FieldType::Text | FieldType::LongText | FieldType::DateTime => {
                let raw = form.text.get(&field.name).cloned().unwrap_or_default();
                if raw.trim().is_empty() {
                    if field.required {
                        errors.push(required_error(field));
                    } else {
                        record.insert(field.name.clone(), Value::Null);
                    }
                } else {
                    record.insert(field.name.clone(), Value::String(raw));
                }
            }
            FieldType::Integer => {
                let raw = form.text.get(&field.name).map(String::as_str).unwrap_or("");
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    if field.required {
                        errors.push(required_error(field));
                    } else {
                        record.insert(field.name.clone(), Value::Null);
                    }
                } else {
                    match trimmed.parse::<i64>() {
                        Ok(number) => {
                            record.insert(field.name.clone(), Value::Number(Number::from(number)));
                        }
                        Err(_) => errors.push(wrong_type(
                            field,
                            format!("{} must be a whole number", field.display_label()),
                        )),
                    }
                }
            }
            FieldType::Float => {
                let raw = form.text.get(&field.name).map(String::as_str).unwrap_or("");
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    if field.required {
                        errors.push(required_error(field));
                    } else {
                        record.insert(field.name.clone(), Value::Null);
                    }
                } else {
                    match trimmed.parse::<f64>() {
                        Ok(number) if number.is_finite() => match Number::from_f64(number) {
                            Some(number) => {
                                record.insert(field.name.clone(), Value::Number(number));
                            }
                            None => errors.push(wrong_type(
                                field,
                                format!("{} must be a finite number", field.display_label()),
                            )),
                        },
                        _ => errors.push(wrong_type(
                            field,
                            format!("{} must be a number", field.display_label()),
                        )),
                    }
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(record)
    } else {
        Err(errors)
    }
}

/// True when a stored record is in the trash (`deleted_at` is set).
pub fn record_is_trashed(record: &Record) -> bool {
    record.get("deleted_at").is_some_and(|value| {
        !value.is_null() && value.as_str().map_or(true, |text| !text.is_empty())
    })
}

/// Format a stored value for list cells.
pub fn display_value(field: &Field, value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "—".to_string(),
        Some(Value::Bool(value)) => {
            if *value {
                "Yes".to_string()
            } else {
                "No".to_string()
            }
        }
        Some(Value::String(text)) => {
            if field.ty == FieldType::LongText {
                let single_line = text.replace('\n', " ");
                if single_line.chars().count() > 60 {
                    let mut out: String = single_line.chars().take(59).collect();
                    out.push('…');
                    out
                } else {
                    single_line
                }
            } else {
                text.clone()
            }
        }
        Some(Value::Number(number)) => number.to_string(),
        Some(other) => other.to_string(),
    }
}

/// Format a field's value for list cells, using joined relation display data
/// when present and falling back to `#id` or `—`.
pub fn display_record_value(field: &Field, record: &Record) -> String {
    if field.references.is_some() {
        if let Some(Value::String(display)) = record.get(&relation_display_key(&field.name)) {
            if !display.trim().is_empty() {
                return display.clone();
            }
        }
        let id = record.get(&field.name);
        if id.is_some_and(|value| !value.is_null()) {
            let raw = display_value(field, id);
            if !raw.is_empty() && raw != "—" {
                return format!("#{raw}");
            }
        }
        return "—".to_string();
    }
    display_value(field, record.get(&field.name))
}

/// Two-click delete confirmation: the first call arms, the second confirms.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeleteArm {
    armed_id: Option<i64>,
}

impl DeleteArm {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true when this call is the confirming click.
    pub fn confirm(&mut self, id: i64) -> bool {
        if self.armed_id == Some(id) {
            self.armed_id = None;
            true
        } else {
            self.armed_id = Some(id);
            false
        }
    }

    pub fn reset(&mut self) {
        self.armed_id = None;
    }

    pub fn armed_id(&self) -> Option<i64> {
        self.armed_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use railui_core::Schema;

    fn post_resource() -> Resource {
        let schema = Schema::from_json_str(
            r#"{
              "version": 1,
              "resources": [{
                "name": "Post",
                "table": "posts",
                "fields": [
                  {"name":"title","type":"text","required":true},
                  {"name":"views","type":"integer","required":false},
                  {"name":"score","type":"float","required":false},
                  {"name":"published","type":"boolean","default":false},
                  {"name":"body","type":"long_text","required":false},
                  {"name":"notes","type":"text","required":true}
                ]
              }]
            }"#,
        )
        .unwrap();
        schema.resource("Post").unwrap().clone()
    }

    #[test]
    fn blank_form_applies_defaults_and_empty_values() {
        let resource = post_resource();
        let values = blank_form(&resource);
        assert_eq!(values.text.get("title").unwrap(), "");
        assert_eq!(values.bools.get("published"), Some(&false));
        assert!(!values.bools.contains_key("title"));
    }

    #[test]
    fn record_to_form_loads_text_numbers_and_booleans() {
        let resource = post_resource();
        let record: Record = serde_json::from_str(
            r#"{"id":3,"title":"Hello","views":12,"score":4.5,"published":true,"body":null,"notes":"n","created_at":"x","updated_at":"y"}"#,
        )
        .unwrap();
        let form = record_to_form(&resource, &record);
        assert_eq!(form.text.get("title").unwrap(), "Hello");
        assert_eq!(form.text.get("views").unwrap(), "12");
        assert_eq!(form.text.get("score").unwrap(), "4.5");
        assert_eq!(form.text.get("body").unwrap(), "");
        assert_eq!(form.bools.get("published"), Some(&true));
    }

    #[test]
    fn form_to_record_converts_types_and_nulls() {
        let resource = post_resource();
        let mut form = blank_form(&resource);
        form.text.insert("title".into(), " Hello ".into());
        form.text.insert("views".into(), "42".into());
        form.text.insert("score".into(), "3.25".into());
        form.text.insert("body".into(), "  ".into());
        form.text.insert("notes".into(), "note".into());
        form.bools.insert("published".into(), true);

        let record = form_to_record(&resource, &form).unwrap();
        assert_eq!(record.get("title"), Some(&Value::String(" Hello ".into())));
        assert_eq!(record.get("views"), Some(&Value::Number(42.into())));
        assert_eq!(record.get("score").unwrap().as_f64(), Some(3.25));
        assert_eq!(record.get("published"), Some(&Value::Bool(true)));
        assert_eq!(record.get("body"), Some(&Value::Null));
        assert_eq!(record.get("notes"), Some(&Value::String("note".into())));
        assert!(!record.contains_key("id"));
    }

    #[test]
    fn form_to_record_reports_required_and_bad_numbers() {
        let resource = post_resource();
        let mut form = blank_form(&resource);
        form.text.insert("views".into(), "12x".into());
        form.text.insert("score".into(), "NaN".into());
        let errors = form_to_record(&resource, &form).unwrap_err();
        let fields: Vec<&str> = errors.iter().map(|e| e.field.as_str()).collect();
        assert!(fields.contains(&"title"));
        assert!(fields.contains(&"notes"));
        assert!(fields.contains(&"views"));
        assert!(fields.contains(&"score"));
        assert!(
            errors
                .iter()
                .filter(|e| e.field == "views" || e.field == "score")
                .all(|e| e.code == FieldErrorCode::WrongType)
        );
        let title_error = errors.iter().find(|e| e.field == "title").unwrap();
        assert_eq!(title_error.code, FieldErrorCode::Required);
        assert!(title_error.message.contains("Title"));
    }

    #[test]
    fn display_value_formats_types() {
        let resource = post_resource();
        let field = resource.field("published").unwrap();
        assert_eq!(display_value(field, Some(&Value::Bool(true))), "Yes");
        assert_eq!(display_value(field, Some(&Value::Bool(false))), "No");
        assert_eq!(display_value(field, Some(&Value::Null)), "—");
        let body = resource.field("body").unwrap();
        let long = "a".repeat(80);
        let shown = display_value(body, Some(&Value::String(long)));
        assert_eq!(shown.chars().count(), 60);
        let number = resource.field("views").unwrap();
        assert_eq!(display_value(number, Some(&Value::Number(7.into()))), "7");
    }

    #[test]
    fn delete_arm_requires_two_clicks_for_same_id() {
        let mut arm = DeleteArm::new();
        assert!(!arm.confirm(5));
        assert_eq!(arm.armed_id(), Some(5));
        // A different record arms instead of deleting.
        assert!(!arm.confirm(6));
        assert_eq!(arm.armed_id(), Some(6));
        assert!(arm.confirm(6));
        assert_eq!(arm.armed_id(), None);
        assert!(!arm.confirm(6));
        arm.reset();
        assert_eq!(arm.armed_id(), None);
    }
}
