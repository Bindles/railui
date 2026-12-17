use std::collections::BTreeMap;
use std::path::Path;

use railui_core::Schema;
use railui_data::{DataError, FieldError, ListQuery, ListResult, Record, Repository};

/// UI-facing error shape: a summary banner plus per-field messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiError {
    pub message: String,
    pub fields: BTreeMap<String, String>,
}

/// Thin adapter around `railui_data::Repository`.
pub struct RuntimeStore {
    repo: Repository,
}

impl RuntimeStore {
    /// Open `<project>/railui.db` and apply pending migrations.
    pub fn open(project_dir: &Path, schema: Schema) -> Result<Self, DataError> {
        let mut repo = Repository::open(project_dir.join("railui.db"), schema)?;
        repo.apply_migrations(&project_dir.join("migrations"))?;
        Ok(Self { repo })
    }

    pub fn open_in_memory(schema: Schema) -> Result<Self, DataError> {
        Ok(Self {
            repo: Repository::open_in_memory(schema)?,
        })
    }

    pub fn schema(&self) -> &Schema {
        self.repo.schema()
    }

    pub fn list(&self, resource: &str, query: &ListQuery) -> Result<ListResult, DataError> {
        self.repo.list(resource, query)
    }

    pub fn get(&self, resource: &str, id: i64) -> Result<Option<Record>, DataError> {
        self.repo.get(resource, id)
    }

    pub fn insert(&mut self, resource: &str, values: &Record) -> Result<Record, DataError> {
        self.repo.insert(resource, values)
    }

    pub fn update(
        &mut self,
        resource: &str,
        id: i64,
        values: &Record,
    ) -> Result<Record, DataError> {
        self.repo.update(resource, id, values)
    }

    pub fn delete(&self, resource: &str, id: i64) -> Result<bool, DataError> {
        self.repo.delete(resource, id)
    }
}

/// Convert a data-layer error into banner text and field errors for forms.
pub fn map_data_error(err: DataError) -> UiError {
    match err {
        DataError::Validation(field_errors) => {
            let fields: BTreeMap<String, String> = field_errors
                .into_iter()
                .map(|FieldError { field, message, .. }| (field, message))
                .collect();
            UiError {
                message: "Please fix the highlighted fields.".to_string(),
                fields,
            }
        }
        DataError::Unique { field, .. } => {
            let mut fields = BTreeMap::new();
            fields.insert(field.clone(), format!("{field} must be unique"));
            UiError {
                message: format!("`{field}` must be unique"),
                fields,
            }
        }
        other => UiError {
            message: other.to_string(),
            fields: BTreeMap::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use railui_data::FieldErrorCode;

    #[test]
    fn validation_errors_become_banner_and_fields() {
        let ui = map_data_error(DataError::Validation(vec![
            FieldError {
                field: "title".into(),
                code: FieldErrorCode::Required,
                message: "Title is required".into(),
            },
            FieldError {
                field: "views".into(),
                code: FieldErrorCode::WrongType,
                message: "views must be a whole number".into(),
            },
        ]));
        assert_eq!(ui.message, "Please fix the highlighted fields.");
        assert_eq!(
            ui.fields.get("title").map(String::as_str),
            Some("Title is required")
        );
        assert_eq!(
            ui.fields.get("views").map(String::as_str),
            Some("views must be a whole number")
        );
    }

    #[test]
    fn unique_error_marks_the_field() {
        let ui = map_data_error(DataError::Unique {
            resource: "Post".into(),
            field: "title".into(),
        });
        assert_eq!(ui.message, "`title` must be unique");
        assert_eq!(
            ui.fields.get("title").map(String::as_str),
            Some("title must be unique")
        );
    }

    #[test]
    fn other_errors_use_their_display_message() {
        let ui = map_data_error(DataError::NotFound {
            resource: "Post".into(),
            id: 9,
        });
        assert_eq!(ui.message, "Post #9 was not found");
        assert!(ui.fields.is_empty());

        let err = DataError::SearchUnsupported("Post".into());
        let ui = map_data_error(err);
        assert!(ui.message.contains("search is not supported"));
        assert!(ui.fields.is_empty());
    }
}
