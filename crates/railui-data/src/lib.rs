//! railui-data: local SQLite storage for railui projects.

pub mod bench;
pub mod error;
pub mod fts;
pub mod migrations;
pub mod repo;
pub mod sql;
pub mod types;
pub mod validate;

pub use bench::{BenchReport, run_bench};
pub use error::{DataError, FieldError, FieldErrorCode};
pub use repo::Repository;
pub use types::{
    ListQuery, ListResult, MigrationReport, MigrationStatus, Page, Record, Sort, SortDir,
};
