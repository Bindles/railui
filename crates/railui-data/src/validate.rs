use chrono::{DateTime, SecondsFormat, Utc};
use railui_core::{Field, FieldType, Resource};
use rusqlite::types::Value as SqlValue;
use serde_json::Value;

use crate::error::{DataError, FieldError, FieldErrorCode};
use crate::sql::{validate_field_ident, validate_ident};
use crate::types::Record;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode {
    Insert,
    Update,
}

pub fn validate_and_convert(
    resource: &Resource,
    values: &Record,
    _mode: WriteMode,
) -> Result<Vec<(String, SqlValue)>, DataError> {
    validate_ident(&resource.table)?;
    for key in values.keys() {
        if key == "id" || key == "created_at" || key == "updated_at" {
            return Err(DataError::ReadOnlyField(key.clone()));
        }
        if resource.field(key).is_none() {
            return Err(DataError::UnknownField {
                resource: resource.name.clone(),
                field: key.clone(),
            });
        }
    }

    let null = Value::Null;
    let mut converted = Vec::with_capacity(resource.fields.len());
    let mut errors = Vec::new();
    for field in &resource.fields {
        validate_field_ident(&field.name)?;
        let value = values
            .get(&field.name)
            .or(field.default.as_ref())
            .unwrap_or(&null);
        if let Some(sql_value) = convert_value(field, value, &mut errors) {
            converted.push((field.name.clone(), sql_value));
        }
    }
    if errors.is_empty() {
        Ok(converted)
    } else {
        Err(DataError::Validation(errors))
    }
}

fn push_error(
    errors: &mut Vec<FieldError>,
    field: &Field,
    code: FieldErrorCode,
    message: impl Into<String>,
) {
    errors.push(FieldError {
        field: field.name.clone(),
        code,
        message: message.into(),
    });
}

fn convert_value(field: &Field, value: &Value, errors: &mut Vec<FieldError>) -> Option<SqlValue> {
    if value.is_null() {
        if field.required {
            push_error(
                errors,
                field,
                FieldErrorCode::Required,
                format!("{} is required", field.display_label()),
            );
        }
        return Some(SqlValue::Null);
    }

    match field.ty {
        FieldType::Text | FieldType::LongText => match value.as_str() {
            Some(text) => {
                if field.required && text.trim().is_empty() {
                    push_error(
                        errors,
                        field,
                        FieldErrorCode::Required,
                        format!("{} is required", field.display_label()),
                    );
                    None
                } else {
                    Some(SqlValue::Text(text.to_string()))
                }
            }
            None => {
                push_error(
                    errors,
                    field,
                    FieldErrorCode::WrongType,
                    format!("{} must be text", field.display_label()),
                );
                None
            }
        },
        FieldType::Integer => match value.as_i64() {
            Some(number) => Some(SqlValue::Integer(number)),
            None => {
                push_error(
                    errors,
                    field,
                    FieldErrorCode::WrongType,
                    format!("{} must be a whole number", field.display_label()),
                );
                None
            }
        },
        FieldType::Float => match value.as_f64() {
            Some(number) if number.is_finite() => Some(SqlValue::Real(number)),
            Some(_) => {
                push_error(
                    errors,
                    field,
                    FieldErrorCode::WrongType,
                    format!("{} must be a finite number", field.display_label()),
                );
                None
            }
            None => {
                push_error(
                    errors,
                    field,
                    FieldErrorCode::WrongType,
                    format!("{} must be a number", field.display_label()),
                );
                None
            }
        },
        FieldType::Boolean => match value.as_bool() {
            Some(flag) => Some(SqlValue::Integer(if flag { 1 } else { 0 })),
            None => {
                push_error(
                    errors,
                    field,
                    FieldErrorCode::WrongType,
                    format!("{} must be true or false", field.display_label()),
                );
                None
            }
        },
        FieldType::DateTime => match value.as_str() {
            Some(text) => {
                if field.required && text.trim().is_empty() {
                    push_error(
                        errors,
                        field,
                        FieldErrorCode::Required,
                        format!("{} is required", field.display_label()),
                    );
                    return None;
                }
                match DateTime::parse_from_rfc3339(text) {
                    Ok(datetime) => Some(SqlValue::Text(
                        datetime
                            .with_timezone(&Utc)
                            .to_rfc3339_opts(SecondsFormat::Millis, true),
                    )),
                    Err(_) => {
                        push_error(
                            errors,
                            field,
                            FieldErrorCode::InvalidDateTime,
                            format!(
                                "{} must be an ISO-8601 / RFC 3339 date and time",
                                field.display_label()
                            ),
                        );
                        None
                    }
                }
            }
            None => {
                push_error(
                    errors,
                    field,
                    FieldErrorCode::WrongType,
                    format!(
                        "{} must be an ISO-8601 / RFC 3339 date and time string",
                        field.display_label()
                    ),
                );
                None
            }
        },
    }
}

/// Used by the repository and tests to convert stored SQLite values back to JSON.
pub fn sql_to_json(
    resource: &Resource,
    field: &Field,
    value: SqlValue,
) -> Result<Value, DataError> {
    match (field.ty, value) {
        (_, SqlValue::Null) => Ok(Value::Null),
        (FieldType::Text | FieldType::LongText | FieldType::DateTime, SqlValue::Text(text)) => {
            Ok(Value::String(text))
        }
        (FieldType::Integer, SqlValue::Integer(number)) => Ok(Value::from(number)),
        (FieldType::Float, SqlValue::Real(number)) if number.is_finite() => Ok(Value::Number(
            serde_json::Number::from_f64(number).ok_or_else(|| DataError::CorruptValue {
                resource: resource.name.clone(),
                field: field.name.clone(),
                message: "non-finite float".to_string(),
            })?,
        )),
        (FieldType::Float, SqlValue::Integer(number)) => Ok(Value::from(number as f64)),
        (FieldType::Boolean, SqlValue::Integer(0)) => Ok(Value::Bool(false)),
        (FieldType::Boolean, SqlValue::Integer(1)) => Ok(Value::Bool(true)),
        (ty, other) => Err(DataError::CorruptValue {
            resource: resource.name.clone(),
            field: field.name.clone(),
            message: format!("stored value {other:?} does not match declared type {ty}"),
        }),
    }
}
