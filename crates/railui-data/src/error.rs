use rusqlite::Error as SqliteError;

#[derive(Debug, thiserror::Error)]
pub enum DataError {
    #[error("unknown resource `{0}`")]
    UnknownResource(String),
    #[error("unknown field `{field}` on `{resource}`")]
    UnknownField { resource: String, field: String },
    #[error("field `{0}` is read-only")]
    ReadOnlyField(String),
    #[error("validation failed")]
    Validation(Vec<FieldError>),
    #[error("`{resource}.{field}` must be unique")]
    Unique { resource: String, field: String },
    #[error("{resource} #{id} was not found")]
    NotFound { resource: String, id: i64 },
    #[error("search is not supported for `{0}`: no searchable fields")]
    SearchUnsupported(String),
    #[error("unsafe identifier `{0}`")]
    UnsafeIdentifier(String),
    #[error("migration `{0}` failed: {1}")]
    MigrationFailed(String, String),
    #[error("applied migration `{0}` was modified")]
    MigrationModified(String),
    #[error("invalid migration file `{0}`: {1}")]
    InvalidMigrationFile(String, String),
    #[error("corrupt value in `{resource}.{field}`: {message}")]
    CorruptValue {
        resource: String,
        field: String,
        message: String,
    },
    #[error("database error: {0}")]
    Sqlite(#[from] SqliteError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    pub field: String,
    pub code: FieldErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldErrorCode {
    Required,
    WrongType,
    InvalidDateTime,
}
