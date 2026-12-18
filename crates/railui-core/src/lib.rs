//! railui-core: schema, screen documents, validation, and grid geometry.
//! This crate has no GPUI and no SQLite dependency.

pub mod error;
pub mod files;
pub mod grid;
pub mod schema;
pub mod screen;

pub use error::ValidationError;
pub use files::{
    load_all_screens, load_schema, load_screen, pretty_json, save_schema, write_atomic,
};
pub use grid::{COLS, MAX_ROWS, ROW_HEIGHT_PX, Size, clamp_rect, clamp_rect_to, min_size};
pub use schema::{
    DEFAULT_SEARCH_WEIGHT, Field, FieldType, Resource, SYSTEM_FIELDS, Schema, humanize,
    relation_display_key, resource_name_to_table, validate_schema, validate_schema_local,
};
pub use screen::{
    Grid, Node, NodeBody, NodeKind, RESERVED_ACTIONS, Rect, ScreenDoc, ScreenKind, validate_screen,
};
