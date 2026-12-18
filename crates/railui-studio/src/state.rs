//! Pure, GPUI-free state for the railui studio builder.
//!
//! The GPUI layer only maps pointer/keyboard events into these methods and
//! paints the exposed state. Nothing in this module opens a window or needs a
//! display.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use railui_codegen::{
    CodegenError, alter_resource, generate_resource, rename_resource_table as codegen_rename_table,
    render_default_screens,
};
use railui_core::{
    COLS, DEFAULT_SEARCH_WEIGHT, Field, FieldType, MAX_ROWS, Node, NodeBody, NodeKind, Rect,
    Resource, Schema, ScreenDoc, ScreenKind, ValidationError, clamp_rect_to, load_schema, min_size,
    pretty_json, resource_name_to_table, validate_screen, write_atomic,
};

pub const STUDIO_HISTORY_LIMIT: usize = 64;
pub const STUDIO_COLS: i32 = COLS;
pub const STUDIO_MAX_ROWS: i32 = MAX_ROWS;
pub const STUDIO_ROW_HEIGHT_PX: f32 = 32.0;
pub const STUDIO_HANDLE_HIT_PX: f32 = 10.0;

/// Editable field values used by Studio's resource and field dialogs. Default
/// parsing and flag rules stay GPUI-free so they can be tested directly.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldDraft {
    pub name: String,
    pub ty: FieldType,
    pub required: bool,
    pub unique: bool,
    pub searchable: bool,
    pub in_list: bool,
    pub default_text: String,
}

impl FieldDraft {
    pub fn new(name: impl Into<String>, ty: FieldType) -> Self {
        Self {
            name: name.into(),
            ty,
            required: false,
            unique: false,
            searchable: false,
            in_list: ty.default_in_list(),
            default_text: String::new(),
        }
    }

    pub fn cycle_type(&mut self) -> FieldType {
        let index = FieldType::ALL
            .iter()
            .position(|candidate| *candidate == self.ty)
            .unwrap_or(0);
        let next = FieldType::ALL[(index + 1) % FieldType::ALL.len()];
        self.ty = next;
        if !next.is_text_like() {
            self.searchable = false;
        }
        self.in_list = next.default_in_list();
        next
    }

    pub fn parse_default(&self) -> Result<Option<serde_json::Value>, String> {
        parse_default_value(self.ty, &self.default_text)
    }

    pub fn to_field(&self) -> Result<Field, String> {
        let default = self.parse_default()?;
        Ok(Field {
            name: self.name.trim().to_string(),
            ty: self.ty,
            required: self.required,
            unique: self.unique,
            searchable: self.searchable && self.ty.is_text_like(),
            in_list: self.in_list,
            search_weight: DEFAULT_SEARCH_WEIGHT,
            references: None,
            display_field: None,
            label: None,
            default,
        })
    }
}

pub fn parse_default_value(ty: FieldType, raw: &str) -> Result<Option<serde_json::Value>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    match ty {
        FieldType::Text | FieldType::LongText | FieldType::DateTime => {
            Ok(Some(serde_json::Value::String(raw.to_string())))
        }
        FieldType::Integer => trimmed
            .parse::<i64>()
            .map(|value| Some(serde_json::Value::from(value)))
            .map_err(|_| format!("Default `{raw}` must be a whole number.")),
        FieldType::Float => trimmed
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| Some(serde_json::json!(value)))
            .ok_or_else(|| format!("Default `{raw}` must be a finite number.")),
        FieldType::Boolean => match trimmed.to_ascii_lowercase().as_str() {
            "true" => Ok(Some(serde_json::Value::Bool(true))),
            "false" => Ok(Some(serde_json::Value::Bool(false))),
            _ => Err(format!("Default `{raw}` must be true or false.")),
        },
    }
}

/// Keyboard shortcuts supported by the Studio window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioShortcut {
    Save,
    Undo,
    Redo,
    Delete,
    Escape,
}

/// Resolve a key press into a Studio shortcut without needing a window.
///
/// Key names are matched case-insensitively. Expected names are `"s"`, `"z"`,
/// `"y"`, `"delete"` (also `"del"`), `"backspace"`, and `"escape"` (also
/// `"esc"`). When `text_input_focused` is true, only Ctrl+S is intercepted so
/// inspector text inputs keep their normal Undo, Redo, Delete, Backspace, and
/// Escape handling. Alt-modified keys and unrelated keys return `None`.
pub fn resolve_shortcut(
    key: &str,
    control: bool,
    shift: bool,
    alt: bool,
    text_input_focused: bool,
) -> Option<StudioShortcut> {
    if alt {
        return None;
    }
    let key = key.to_ascii_lowercase();
    if text_input_focused {
        return (control && !shift && key == "s").then_some(StudioShortcut::Save);
    }
    if control {
        if shift {
            return (key == "z").then_some(StudioShortcut::Redo);
        }
        return match key.as_str() {
            "s" => Some(StudioShortcut::Save),
            "z" => Some(StudioShortcut::Undo),
            "y" => Some(StudioShortcut::Redo),
            _ => None,
        };
    }
    if shift {
        return None;
    }
    match key.as_str() {
        "delete" | "del" | "backspace" => Some(StudioShortcut::Delete),
        "escape" | "esc" => Some(StudioShortcut::Escape),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerPx {
    pub x: f32,
    pub y: f32,
}

impl PointerPx {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Pixel geometry for the canvas. `origin_x`/`origin_y` are the window pixel
/// coordinates of the page's top-left corner when `scroll_y == 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasMetrics {
    pub origin_x: f32,
    pub origin_y: f32,
    pub page_width: f32,
    pub scroll_y: f32,
}

impl CanvasMetrics {
    pub fn cell_w(&self) -> f32 {
        self.page_width / STUDIO_COLS as f32
    }

    /// Grid cell under a window pixel position. Values can be negative or
    /// beyond the board; callers clamp or hit-test.
    pub fn cell_at(&self, p: PointerPx) -> (i32, i32) {
        let cell_w = if self.page_width > 0.0 {
            self.cell_w()
        } else {
            1.0
        };
        let col = ((p.x - self.origin_x) / cell_w).floor() as i32;
        let row = ((p.y - self.origin_y + self.scroll_y) / STUDIO_ROW_HEIGHT_PX).floor() as i32;
        (col, row)
    }

    /// Window-pixel bounds of a grid rect: `(x, y, w, h)`.
    pub fn rect_px(&self, r: Rect) -> (f32, f32, f32, f32) {
        let cell_w = self.cell_w();
        (
            self.origin_x + r.x as f32 * cell_w,
            self.origin_y - self.scroll_y + r.y as f32 * STUDIO_ROW_HEIGHT_PX,
            r.w as f32 * cell_w,
            r.h as f32 * STUDIO_ROW_HEIGHT_PX,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeHandle {
    East,
    South,
    SouthEast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragModeKind {
    Move,
    Resize(ResizeHandle),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DragPreview {
    pub node_id: Option<String>,
    pub mode: DragModeKind,
    pub rect: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PointerOutcome {
    None,
    Selected(Option<String>),
    DragStarted,
    Committed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskStatus {
    Unchanged,
    Reloaded,
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenEntry {
    pub id: String,
    pub title: String,
    pub kind: ScreenKind,
    pub resource: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StudioError {
    #[error("I/O error at {path}: {message}")]
    Io { path: PathBuf, message: String },
    #[error("invalid screen JSON in {path}: {message}")]
    Json { path: PathBuf, message: String },
    #[error("project or screen is invalid: {0}")]
    Core(String),
    #[error("no screen files in {screens_dir}")]
    NoScreens { screens_dir: PathBuf },
    #[error("screen `{id}` was not found")]
    ScreenNotFound { id: String },
    #[error("save or discard the current screen first")]
    UnsavedChanges,
    #[error("the screen file changed on disk")]
    ExternalChange,
    #[error("screen has validation errors")]
    Validation(Vec<ValidationError>),
    #[error("node `{id}` was not found")]
    NodeNotFound { id: String },
    #[error("node `{id}` has the wrong kind for this edit")]
    WrongNodeKind { id: String },
    #[error("screen `{id}` already exists")]
    ScreenExists { id: String },
    #[error("resource `{name}` was not found")]
    ResourceNotFound { name: String },
    #[error("schema.json changed on disk; restart Studio to reload it")]
    SchemaChanged,
    #[error("the last screen cannot be deleted")]
    LastScreen,
}

impl From<CodegenError> for StudioError {
    fn from(err: CodegenError) -> Self {
        match err {
            CodegenError::Io { path, message } => StudioError::Io { path, message },
            CodegenError::Validation(errors) => StudioError::Validation(errors),
            CodegenError::Conflict(message) => StudioError::Core(message),
            CodegenError::TargetNotEmpty(path) => StudioError::Core(format!(
                "target `{}` already exists and is not empty",
                path.display()
            )),
        }
    }
}

#[derive(Clone, Debug)]
struct Snapshot {
    screen: ScreenDoc,
    selection: Option<String>,
}

#[derive(Clone, Copy, Debug)]
enum ActiveDragMode {
    Move,
    Resize(ResizeHandle),
}

#[derive(Clone, Debug)]
struct ActiveDrag {
    node_id: String,
    mode: ActiveDragMode,
    start_rect: Rect,
    grab_dx: f32,
    grab_dy: f32,
}

#[derive(Debug)]
pub struct StudioState {
    project_dir: PathBuf,
    schema: Schema,
    entries: Vec<ScreenEntry>,
    screen: ScreenDoc,
    screen_path: PathBuf,
    selection: Option<String>,
    drag: Option<ActiveDrag>,
    preview: Option<DragPreview>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    coalesce_key: Option<String>,
    saved_json: String,
    disk_json: String,
    disk_conflict: bool,
    diagnostics: Vec<ValidationError>,
    last_recovery: Option<String>,
    recovery_notice: Option<String>,
}

fn io_err(path: &Path, err: std::io::Error) -> StudioError {
    StudioError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    }
}

fn format_errors(errors: &[ValidationError]) -> String {
    errors
        .iter()
        .map(|error| error.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}

const RECOVERY_VERSION: u32 = 1;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct RecoveryFile {
    version: u32,
    screen_id: String,
    base_saved_json: String,
    base_disk_raw: String,
    screen_json: String,
}

fn config_path(project_dir: &Path) -> PathBuf {
    project_dir.join(".railui").join("studio.json")
}

fn safe_recovery_stem(screen_id: &str) -> String {
    let mut stem = String::with_capacity(screen_id.len());
    for ch in screen_id.chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
            stem.push(ch);
        } else {
            stem.push('_');
        }
    }
    if stem.is_empty() {
        stem.push_str("screen");
    }
    stem
}

/// Path of the automatic recovery snapshot for a screen.
pub fn recovery_path_for(project_dir: &Path, screen_id: &str) -> PathBuf {
    project_dir
        .join(".railui")
        .join("recovery")
        .join(format!("{}.json", safe_recovery_stem(screen_id)))
}

fn read_last_screen(project_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(config_path(project_dir)).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .get("last_screen")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
}

fn write_last_screen(project_dir: &Path, screen_id: &str) -> std::io::Result<()> {
    let mut text = serde_json::to_string(&serde_json::json!({ "last_screen": screen_id }))
        .map_err(std::io::Error::other)?;
    text.push('\n');
    write_atomic(&config_path(project_dir), text.as_bytes())
}

fn load_validated_screen(path: &Path, schema: &Schema) -> Result<(ScreenDoc, String), StudioError> {
    let raw = fs::read_to_string(path).map_err(|err| io_err(path, err))?;
    let screen = ScreenDoc::from_json_str(&raw).map_err(|errors| StudioError::Json {
        path: path.to_path_buf(),
        message: format_errors(&errors),
    })?;
    if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
        if stem != screen.id {
            return Err(StudioError::Core(format!(
                "{}: file name `{stem}.json` does not match screen id `{}`",
                path.display(),
                screen.id
            )));
        }
    }
    validate_screen(schema, &screen).map_err(|errors| {
        StudioError::Core(format!("{}: {}", path.display(), format_errors(&errors)))
    })?;
    Ok((screen, raw))
}

fn scan_entries(project_dir: &Path, schema: &Schema) -> Result<Vec<ScreenEntry>, StudioError> {
    let screens_dir = project_dir.join("screens");
    if !screens_dir.is_dir() {
        return Err(StudioError::NoScreens { screens_dir });
    }
    let read_dir = fs::read_dir(&screens_dir).map_err(|err| io_err(&screens_dir, err))?;
    let mut paths: Vec<PathBuf> = read_dir
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .collect();
    paths.sort();
    let mut entries = Vec::new();
    for path in paths {
        let (screen, _raw) = load_validated_screen(&path, schema)?;
        entries.push(ScreenEntry {
            id: screen.id,
            title: screen.title,
            kind: screen.kind,
            resource: screen.resource,
            path,
        });
    }
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(entries)
}

fn default_size(kind: NodeKind) -> (i32, i32) {
    match kind {
        NodeKind::Heading => (8, 1),
        NodeKind::Text => (8, 2),
        NodeKind::Field => (8, 2),
        NodeKind::Button => (4, 2),
        NodeKind::Search => (8, 2),
        NodeKind::Table => (22, 12),
        NodeKind::Divider => (22, 1),
    }
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn point_in_rect(px: f32, py: f32, rect: Rect, cell_w: f32) -> bool {
    let x = rect.x as f32 * cell_w;
    let y = rect.y as f32 * STUDIO_ROW_HEIGHT_PX;
    let w = rect.w as f32 * cell_w;
    let h = rect.h as f32 * STUDIO_ROW_HEIGHT_PX;
    px >= x && px < x + w && py >= y && py < y + h
}

fn hit_handle(node: &Node, px: f32, py: f32, cell_w: f32) -> Option<ResizeHandle> {
    let rect = node.rect;
    let x = rect.x as f32 * cell_w;
    let y = rect.y as f32 * STUDIO_ROW_HEIGHT_PX;
    let w = rect.w as f32 * cell_w;
    let h = rect.h as f32 * STUDIO_ROW_HEIGHT_PX;
    let near = |hx: f32, hy: f32| {
        (px - hx).abs() <= STUDIO_HANDLE_HIT_PX && (py - hy).abs() <= STUDIO_HANDLE_HIT_PX
    };
    if near(x + w, y + h) {
        Some(ResizeHandle::SouthEast)
    } else if near(x + w, y + h / 2.0) {
        Some(ResizeHandle::East)
    } else if near(x + w / 2.0, y + h) {
        Some(ResizeHandle::South)
    } else {
        None
    }
}

impl StudioState {
    pub fn open(
        project_dir: impl AsRef<Path>,
        requested_screen: Option<&str>,
    ) -> Result<Self, StudioError> {
        let project_dir = project_dir.as_ref().to_path_buf();
        let schema = load_schema(&project_dir)
            .map_err(|errors| StudioError::Core(format_errors(&errors)))?;
        let entries = scan_entries(&project_dir, &schema)?;
        if entries.is_empty() {
            return Err(StudioError::NoScreens {
                screens_dir: project_dir.join("screens"),
            });
        }

        let chosen_id = match requested_screen {
            Some(id) => {
                if entries.iter().any(|entry| entry.id == id) {
                    id.to_string()
                } else {
                    return Err(StudioError::ScreenNotFound { id: id.to_string() });
                }
            }
            None => read_last_screen(&project_dir)
                .filter(|id| entries.iter().any(|entry| &entry.id == id))
                .unwrap_or_else(|| entries[0].id.clone()),
        };
        let entry = entries
            .iter()
            .find(|entry| entry.id == chosen_id)
            .cloned()
            .ok_or_else(|| StudioError::ScreenNotFound { id: chosen_id })?;
        let (screen, raw) = load_validated_screen(&entry.path, &schema)?;
        let saved_json = pretty_json(&screen).map_err(|err| StudioError::Json {
            path: entry.path.clone(),
            message: err.to_string(),
        })?;
        let diagnostics = validate_screen(&schema, &screen).err().unwrap_or_default();
        let mut state = Self {
            project_dir: project_dir.clone(),
            schema,
            entries,
            screen_path: entry.path,
            screen,
            selection: None,
            drag: None,
            preview: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            coalesce_key: None,
            saved_json,
            disk_json: raw,
            disk_conflict: false,
            diagnostics,
            last_recovery: None,
            recovery_notice: None,
        };
        state.apply_recovery_if_present();
        let _ = write_last_screen(&project_dir, &state.screen.id);
        Ok(state)
    }

    pub fn project_dir(&self) -> &Path {
        &self.project_dir
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn screens(&self) -> &[ScreenEntry] {
        &self.entries
    }

    pub fn screen(&self) -> &ScreenDoc {
        &self.screen
    }

    pub fn screen_path(&self) -> &Path {
        &self.screen_path
    }

    /// Recovery snapshot path for the open screen.
    pub fn recovery_path(&self) -> PathBuf {
        recovery_path_for(&self.project_dir, &self.screen.id)
    }

    /// Message set by `open` when unsaved edits were restored.
    pub fn recovery_notice(&self) -> Option<&str> {
        self.recovery_notice.as_deref()
    }

    pub fn selection(&self) -> Option<&str> {
        self.selection.as_deref()
    }

    pub fn selected_node(&self) -> Option<&Node> {
        self.selection
            .as_deref()
            .and_then(|id| self.screen.node(id))
    }

    pub fn drag_preview(&self) -> Option<&DragPreview> {
        self.preview.as_ref()
    }

    /// Number of rows on the page (at least 20, at most 120).
    pub fn page_rows(&self) -> i32 {
        (self.screen.max_row() + 2).max(20).min(STUDIO_MAX_ROWS)
    }

    pub fn page_height_px(&self) -> f32 {
        self.page_rows() as f32 * STUDIO_ROW_HEIGHT_PX
    }

    pub fn is_dirty(&self) -> bool {
        self.canonical_json() != self.saved_json
    }

    /// Returns `Conflict` while an external edit waits for Overwrite/Discard.
    pub fn disk_status(&self) -> DiskStatus {
        if self.disk_conflict {
            DiskStatus::Conflict
        } else {
            DiskStatus::Unchanged
        }
    }

    pub fn diagnostics(&self) -> &[ValidationError] {
        &self.diagnostics
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    fn canonical_json(&self) -> String {
        pretty_json(&self.screen).unwrap_or_default()
    }

    fn remove_recovery_file(&mut self) {
        let path = self.recovery_path();
        let _ = fs::remove_file(path);
        self.last_recovery = None;
    }

    fn recovery_snapshot(&self) -> Result<(PathBuf, String), StudioError> {
        let path = self.recovery_path();
        let snapshot = RecoveryFile {
            version: RECOVERY_VERSION,
            screen_id: self.screen.id.clone(),
            base_saved_json: self.saved_json.clone(),
            base_disk_raw: self.disk_json.clone(),
            screen_json: self.canonical_json(),
        };
        let mut text =
            serde_json::to_string_pretty(&snapshot).map_err(|err| StudioError::Json {
                path: path.clone(),
                message: err.to_string(),
            })?;
        text.push('\n');
        Ok((path, text))
    }

    /// Write the current unsaved edits to `.railui/recovery/<screen>.json`.
    /// Clean screens clear the recovery snapshot and return `Ok(None)`.
    pub fn write_recovery(&mut self) -> Result<Option<PathBuf>, StudioError> {
        if !self.is_dirty() {
            self.remove_recovery_file();
            return Ok(None);
        }
        let (path, text) = self.recovery_snapshot()?;
        if self.last_recovery.as_deref() == Some(text.as_str()) && path.is_file() {
            return Ok(Some(path));
        }
        write_atomic(&path, text.as_bytes()).map_err(|err| io_err(&path, err))?;
        self.last_recovery = Some(text);
        Ok(Some(path))
    }

    /// Restore a valid recovery snapshot for the current screen if it differs
    /// from the file on disk. Corrupt, stale, or non-matching snapshots are
    /// ignored so startup never fails because of recovery data.
    fn apply_recovery_if_present(&mut self) -> bool {
        let path = self.recovery_path();
        let Ok(raw) = fs::read_to_string(&path) else {
            return false;
        };
        let Ok(snapshot) = serde_json::from_str::<RecoveryFile>(&raw) else {
            return false;
        };
        if snapshot.version != RECOVERY_VERSION || snapshot.screen_id != self.screen.id {
            return false;
        }
        let Ok(recovered) = ScreenDoc::from_json_str(&snapshot.screen_json) else {
            return false;
        };
        if recovered.id != self.screen.id || validate_screen(&self.schema, &recovered).is_err() {
            return false;
        }
        let Ok(recovered_json) = pretty_json(&recovered) else {
            return false;
        };
        if recovered_json == snapshot.base_saved_json {
            // Snapshot carries no edits relative to its own baseline; drop it.
            let _ = fs::remove_file(&path);
            self.last_recovery = None;
            return false;
        }
        let Ok(disk_saved_json) = pretty_json(&self.screen) else {
            return false;
        };
        if recovered_json == disk_saved_json {
            // The snapshot matches the current disk file; it carries no edits.
            let _ = fs::remove_file(&path);
            self.last_recovery = None;
            return false;
        }
        let current_raw = self.disk_json.clone();
        self.screen = recovered;
        self.saved_json = snapshot.base_saved_json;
        self.disk_json = snapshot.base_disk_raw;
        self.disk_conflict = current_raw != self.disk_json;
        self.selection = None;
        self.drag = None;
        self.preview = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.coalesce_key = None;
        self.refresh_diagnostics();
        self.last_recovery = Some(raw);
        self.recovery_notice = Some(if self.disk_conflict {
            "Recovered unsaved edits, but the file changed on disk. Choose Overwrite or Discard."
                .to_string()
        } else {
            "Recovered unsaved edits.".to_string()
        });
        true
    }

    fn refresh_diagnostics(&mut self) {
        self.diagnostics = validate_screen(&self.schema, &self.screen)
            .err()
            .unwrap_or_default();
    }

    fn push_undo_snapshot(&mut self) {
        let snapshot = Snapshot {
            screen: self.screen.clone(),
            selection: self.selection.clone(),
        };
        if self.undo_stack.len() == STUDIO_HISTORY_LIMIT {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snapshot);
        self.redo_stack.clear();
    }

    fn begin_mutation(&mut self, key: Option<String>) {
        let coalesced = matches!(
            (&self.coalesce_key, &key),
            (Some(previous), Some(next)) if previous == next
        );
        if !coalesced {
            self.push_undo_snapshot();
        }
        self.coalesce_key = key;
    }

    fn restore_snapshot(&mut self, snapshot: Snapshot) {
        self.screen = snapshot.screen;
        self.selection = snapshot
            .selection
            .filter(|id| self.screen.node(id).is_some());
        self.drag = None;
        self.preview = None;
        self.coalesce_key = None;
        self.refresh_diagnostics();
    }

    pub fn select(&mut self, id: Option<&str>) {
        let next = id.and_then(|id| self.screen.node(id).map(|_| id.to_string()));
        if next != self.selection {
            self.selection = next;
        }
        self.coalesce_key = None;
    }

    fn install_loaded_screen(
        &mut self,
        screen: ScreenDoc,
        raw: String,
        path: PathBuf,
    ) -> Result<(), StudioError> {
        let saved_json = pretty_json(&screen).map_err(|err| StudioError::Json {
            path: path.clone(),
            message: err.to_string(),
        })?;
        self.screen = screen;
        self.screen_path = path;
        self.saved_json = saved_json;
        self.disk_json = raw;
        self.disk_conflict = false;
        self.selection = None;
        self.drag = None;
        self.preview = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.coalesce_key = None;
        self.refresh_diagnostics();
        self.apply_recovery_if_present();
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|item| item.id == self.screen.id)
        {
            existing.title = self.screen.title.clone();
            existing.kind = self.screen.kind;
            existing.resource = self.screen.resource.clone();
        }
        let _ = write_last_screen(&self.project_dir, &self.screen.id);
        Ok(())
    }

    fn activate_entry(&mut self, entry: &ScreenEntry) -> Result<(), StudioError> {
        self.remove_recovery_file();
        self.recovery_notice = None;
        let (screen, raw) = load_validated_screen(&entry.path, &self.schema)?;
        self.install_loaded_screen(screen, raw, entry.path.clone())
    }

    pub fn switch_screen(&mut self, screen_id: &str) -> Result<(), StudioError> {
        if screen_id == self.screen.id {
            return Ok(());
        }
        if self.is_dirty() {
            return Err(StudioError::UnsavedChanges);
        }
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == screen_id)
            .cloned()
            .ok_or_else(|| StudioError::ScreenNotFound {
                id: screen_id.to_string(),
            })?;
        self.activate_entry(&entry)
    }

    /// Missing default screens for all resources, in schema and list/new/edit
    /// order. Used by the Studio's new-screen dialog.
    pub fn missing_screens(&self) -> Vec<(String, ScreenKind)> {
        let mut missing = Vec::new();
        for resource in &self.schema.resources {
            for kind in [ScreenKind::List, ScreenKind::New, ScreenKind::Edit] {
                let id = ScreenDoc::screen_id(&resource.table, kind);
                if !self.entries.iter().any(|entry| entry.id == id) {
                    missing.push((resource.name.clone(), kind));
                }
            }
        }
        missing
    }

    /// Create the missing default screen for a resource and switch to it.
    /// Refuses while the current screen is dirty, and never overwrites an
    /// existing file.
    pub fn create_screen(
        &mut self,
        resource_name: &str,
        kind: ScreenKind,
    ) -> Result<String, StudioError> {
        if self.is_dirty() {
            return Err(StudioError::UnsavedChanges);
        }
        let resource = self
            .schema
            .resource(resource_name)
            .cloned()
            .ok_or_else(|| StudioError::ResourceNotFound {
                name: resource_name.to_string(),
            })?;
        let id = ScreenDoc::screen_id(&resource.table, kind);
        let path = self.project_dir.join("screens").join(format!("{id}.json"));
        if self.entries.iter().any(|entry| entry.id == id) || path.exists() {
            return Err(StudioError::ScreenExists { id });
        }
        let screen = render_default_screens(&resource)
            .into_iter()
            .find(|screen| screen.kind == kind)
            .ok_or_else(|| StudioError::Core(format!("could not render default screen `{id}`")))?;
        validate_screen(&self.schema, &screen).map_err(StudioError::Validation)?;
        let json = pretty_json(&screen).map_err(|err| StudioError::Json {
            path: path.clone(),
            message: err.to_string(),
        })?;
        write_atomic(&path, json.as_bytes()).map_err(|err| io_err(&path, err))?;
        let _ = fs::remove_file(recovery_path_for(&self.project_dir, &id));
        let entry = ScreenEntry {
            id: id.clone(),
            title: screen.title.clone(),
            kind: screen.kind,
            resource: screen.resource.clone(),
            path,
        };
        self.entries.push(entry.clone());
        self.entries.sort_by(|a, b| a.id.cmp(&b.id));
        self.activate_entry(&entry)?;
        Ok(id)
    }

    /// Delete the open screen file and switch to the next remaining screen.
    /// Refuses dirty screens, external changes, and deleting the last screen.
    pub fn delete_current_screen(&mut self) -> Result<String, StudioError> {
        if self.is_dirty() {
            return Err(StudioError::UnsavedChanges);
        }
        if self.entries.len() <= 1 {
            return Err(StudioError::LastScreen);
        }
        let raw =
            fs::read_to_string(&self.screen_path).map_err(|err| io_err(&self.screen_path, err))?;
        if raw != self.disk_json {
            self.disk_conflict = true;
            return Err(StudioError::ExternalChange);
        }
        let current_id = self.screen.id.clone();
        let current_index = self
            .entries
            .iter()
            .position(|entry| entry.id == current_id)
            .ok_or_else(|| StudioError::ScreenNotFound {
                id: current_id.clone(),
            })?;
        let next_entry = if current_index + 1 < self.entries.len() {
            self.entries[current_index + 1].clone()
        } else {
            self.entries[current_index - 1].clone()
        };
        // Load the replacement before removing the current file so a bad
        // sibling cannot leave Studio pointing at a deleted screen.
        let (next_screen, next_raw) = load_validated_screen(&next_entry.path, &self.schema)?;
        fs::remove_file(&self.screen_path).map_err(|err| io_err(&self.screen_path, err))?;
        // Recovery cleanup is best effort after the primary file is gone; a
        // stale snapshot must not make a completed delete look like a failure.
        let _ = fs::remove_file(recovery_path_for(&self.project_dir, &current_id));
        self.entries.retain(|entry| entry.id != current_id);
        self.install_loaded_screen(next_screen, next_raw, next_entry.path.clone())?;
        Ok(current_id)
    }

    fn ensure_clean_schema_for_edit(&self) -> Result<(), StudioError> {
        if self.is_dirty() {
            return Err(StudioError::UnsavedChanges);
        }
        let schema = load_schema(&self.project_dir)
            .map_err(|errors| StudioError::Core(format_errors(&errors)))?;
        if schema != self.schema {
            return Err(StudioError::SchemaChanged);
        }
        Ok(())
    }

    fn reload_schema_state(&mut self) -> Result<(), StudioError> {
        self.schema = load_schema(&self.project_dir)
            .map_err(|errors| StudioError::Core(format_errors(&errors)))?;
        self.refresh_diagnostics();
        Ok(())
    }

    fn reload_schema_and_entries(&mut self) -> Result<(), StudioError> {
        let schema = load_schema(&self.project_dir)
            .map_err(|errors| StudioError::Core(format_errors(&errors)))?;
        let entries = scan_entries(&self.project_dir, &schema)?;
        self.schema = schema;
        self.entries = entries;
        self.refresh_diagnostics();
        Ok(())
    }

    /// Add a resource through the codegen pipeline: schema, create migration,
    /// default screens, and generated models. Studio then opens the new list
    /// screen. The database migration is left for `railui migrate`.
    pub fn create_resource(
        &mut self,
        name: &str,
        table: Option<&str>,
        field: Field,
    ) -> Result<String, StudioError> {
        self.ensure_clean_schema_for_edit()?;
        let name = name.trim();
        let table = table
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| resource_name_to_table(name));
        let resource = Resource {
            name: name.to_string(),
            table: table.clone(),
            fields: vec![field],
            soft_delete: false,
        };
        if let Err(err) = generate_resource(&self.project_dir, resource) {
            // Codegen writes several files. If a late write fails, re-read
            // disk so Studio does not keep a stale schema or screen list.
            let _ = self.reload_schema_and_entries();
            return Err(err.into());
        }
        self.reload_schema_and_entries()?;
        let list_id = ScreenDoc::screen_id(&table, ScreenKind::List);
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == list_id)
            .cloned()
            .ok_or_else(|| StudioError::ScreenNotFound {
                id: list_id.clone(),
            })?;
        self.activate_entry(&entry)?;
        Ok(list_id)
    }

    /// Add a field to an existing resource through `alter_resource`: schema,
    /// additive migration, and generated models. Existing screens are kept.
    pub fn add_field(&mut self, resource_name: &str, field: Field) -> Result<(), StudioError> {
        self.ensure_clean_schema_for_edit()?;
        let mut resource = self
            .schema
            .resource(resource_name)
            .cloned()
            .ok_or_else(|| StudioError::ResourceNotFound {
                name: resource_name.to_string(),
            })?;
        resource.fields.push(field);
        if let Err(err) = alter_resource(&self.project_dir, resource) {
            let _ = self.reload_schema_state();
            return Err(err.into());
        }
        self.reload_schema_state()?;
        Ok(())
    }

    /// Rename a resource's table through codegen. This is the real screen
    /// file/id rename path: screen ids and files for the resource move from
    /// `<old_table>.<kind>` to `<new_table>.<kind>`, and the migration renames
    /// the SQLite table while rebuilding generated indexes and FTS objects.
    pub fn rename_resource_table(
        &mut self,
        resource_name: &str,
        new_table: &str,
    ) -> Result<(), StudioError> {
        self.ensure_clean_schema_for_edit()?;
        let resource = self
            .schema
            .resource(resource_name)
            .cloned()
            .ok_or_else(|| StudioError::ResourceNotFound {
                name: resource_name.to_string(),
            })?;
        let old_table = resource.table.clone();
        let new_table = new_table.trim().to_string();
        if new_table == old_table {
            return Ok(());
        }
        let current_kind = self.screen.kind;
        let current_was_renamed = self.screen.resource == resource_name;
        if let Err(err) = codegen_rename_table(&self.project_dir, resource_name, &new_table) {
            let _ = self.reload_schema_and_entries();
            return Err(err.into());
        }
        for kind in [ScreenKind::List, ScreenKind::New, ScreenKind::Edit] {
            let old_id = ScreenDoc::screen_id(&old_table, kind);
            let _ = fs::remove_file(recovery_path_for(&self.project_dir, &old_id));
        }
        self.reload_schema_and_entries()?;
        if current_was_renamed {
            let table = self
                .schema
                .resource(resource_name)
                .ok_or_else(|| StudioError::ResourceNotFound {
                    name: resource_name.to_string(),
                })?
                .table
                .clone();
            let new_id = ScreenDoc::screen_id(&table, current_kind);
            let entry = self
                .entries
                .iter()
                .find(|entry| entry.id == new_id)
                .cloned()
                .ok_or_else(|| StudioError::ScreenNotFound { id: new_id.clone() })?;
            self.activate_entry(&entry)?;
        }
        Ok(())
    }

    fn apply_disk_bytes(&mut self, raw: String) -> Result<(), StudioError> {
        let screen = ScreenDoc::from_json_str(&raw).map_err(|errors| StudioError::Json {
            path: self.screen_path.clone(),
            message: format_errors(&errors),
        })?;
        if let Some(stem) = self.screen_path.file_stem().and_then(|stem| stem.to_str()) {
            if stem != screen.id {
                return Err(StudioError::Core(format!(
                    "{}: file name `{stem}.json` does not match screen id `{}`",
                    self.screen_path.display(),
                    screen.id
                )));
            }
        }
        validate_screen(&self.schema, &screen)
            .map_err(|errors| StudioError::Core(format_errors(&errors)))?;
        let saved_json = pretty_json(&screen).map_err(|err| StudioError::Json {
            path: self.screen_path.clone(),
            message: err.to_string(),
        })?;
        self.screen = screen;
        self.saved_json = saved_json;
        self.disk_json = raw;
        self.disk_conflict = false;
        self.selection = None;
        self.drag = None;
        self.preview = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.coalesce_key = None;
        self.refresh_diagnostics();
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.id == self.screen.id)
        {
            entry.title = self.screen.title.clone();
            entry.kind = self.screen.kind;
            entry.resource = self.screen.resource.clone();
        }
        self.remove_recovery_file();
        self.recovery_notice = None;
        Ok(())
    }

    /// Compare disk bytes with the last seen disk bytes. Clean external edits
    /// reload; dirty screens with external edits report `Conflict`.
    pub fn poll_external_change(&mut self) -> Result<DiskStatus, StudioError> {
        let raw =
            fs::read_to_string(&self.screen_path).map_err(|err| io_err(&self.screen_path, err))?;
        if raw == self.disk_json {
            self.disk_conflict = false;
            return Ok(DiskStatus::Unchanged);
        }
        if self.is_dirty() {
            self.disk_conflict = true;
            return Ok(DiskStatus::Conflict);
        }
        self.apply_disk_bytes(raw)?;
        Ok(DiskStatus::Reloaded)
    }

    /// Manual reload for a clean screen. Same conflict guard as polling.
    pub fn reload_if_clean(&mut self) -> Result<DiskStatus, StudioError> {
        self.poll_external_change()
    }

    /// Re-read the file from disk, dropping local edits, history and selection.
    pub fn discard_changes(&mut self) -> Result<(), StudioError> {
        let raw =
            fs::read_to_string(&self.screen_path).map_err(|err| io_err(&self.screen_path, err))?;
        self.apply_disk_bytes(raw)
    }

    fn validate_for_save(&mut self) -> Result<(), StudioError> {
        self.refresh_diagnostics();
        if self.diagnostics.is_empty() {
            Ok(())
        } else {
            Err(StudioError::Validation(self.diagnostics.clone()))
        }
    }

    fn persist(&mut self) -> Result<PathBuf, StudioError> {
        let json = pretty_json(&self.screen).map_err(|err| StudioError::Json {
            path: self.screen_path.clone(),
            message: err.to_string(),
        })?;
        write_atomic(&self.screen_path, json.as_bytes())
            .map_err(|err| io_err(&self.screen_path, err))?;
        self.saved_json = json.clone();
        self.disk_json = json;
        self.disk_conflict = false;
        self.coalesce_key = None;
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.id == self.screen.id)
        {
            entry.title = self.screen.title.clone();
        }
        self.remove_recovery_file();
        self.recovery_notice = None;
        let _ = write_last_screen(&self.project_dir, &self.screen.id);
        Ok(self.screen_path.clone())
    }

    pub fn save(&mut self) -> Result<PathBuf, StudioError> {
        self.validate_for_save()?;
        match fs::read_to_string(&self.screen_path) {
            Ok(raw) => {
                if raw != self.disk_json {
                    self.disk_conflict = true;
                    return Err(StudioError::ExternalChange);
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.disk_conflict = true;
                return Err(StudioError::ExternalChange);
            }
            Err(err) => return Err(io_err(&self.screen_path, err)),
        }
        self.persist()
    }

    pub fn save_overwrite(&mut self) -> Result<PathBuf, StudioError> {
        self.validate_for_save()?;
        self.persist()
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo_stack.pop() else {
            return false;
        };
        let current = Snapshot {
            screen: self.screen.clone(),
            selection: self.selection.clone(),
        };
        if self.redo_stack.len() == STUDIO_HISTORY_LIMIT {
            self.redo_stack.remove(0);
        }
        self.redo_stack.push(current);
        self.restore_snapshot(previous);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = Snapshot {
            screen: self.screen.clone(),
            selection: self.selection.clone(),
        };
        if self.undo_stack.len() == STUDIO_HISTORY_LIMIT {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(current);
        self.restore_snapshot(next);
        true
    }

    fn next_node_id(&self, kind: NodeKind) -> String {
        let prefix = kind.as_str();
        let used: BTreeSet<&str> = self
            .screen
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect();
        let mut number = 1usize;
        loop {
            let candidate = format!("{prefix}-{number}");
            if !used.contains(candidate.as_str()) {
                return candidate;
            }
            number += 1;
        }
    }

    fn find_free_rect(&self, kind: NodeKind) -> Rect {
        let (w, h) = default_size(kind);
        for y in 0..=(STUDIO_MAX_ROWS - h) {
            for x in 0..=(STUDIO_COLS - w) {
                let candidate = Rect::new(x, y, w, h);
                if !self
                    .screen
                    .nodes
                    .iter()
                    .any(|node| rects_overlap(candidate, node.rect))
                {
                    return candidate;
                }
            }
        }
        let max_bottom = self
            .screen
            .nodes
            .iter()
            .map(|node| node.rect.y + node.rect.h)
            .max()
            .unwrap_or(0);
        let y = max_bottom.min(STUDIO_MAX_ROWS - h).max(0);
        clamp_rect_to(Rect::new(0, y, w, h), kind, STUDIO_COLS, STUDIO_MAX_ROWS)
    }

    fn default_body(&self, kind: NodeKind) -> NodeBody {
        match kind {
            NodeKind::Heading => NodeBody::Heading {
                text: "Heading".to_string(),
            },
            NodeKind::Text => NodeBody::Text {
                text: "Text".to_string(),
            },
            NodeKind::Field => {
                let field = self
                    .schema
                    .resource(&self.screen.resource)
                    .and_then(|resource| resource.fields.first())
                    .map(|field| field.name.clone())
                    .unwrap_or_default();
                NodeBody::Field { field, label: None }
            }
            NodeKind::Button => {
                if self.screen.kind == ScreenKind::List {
                    NodeBody::Button {
                        label: "New".to_string(),
                        action: "new_record".to_string(),
                    }
                } else {
                    NodeBody::Button {
                        label: "Save".to_string(),
                        action: "save_record".to_string(),
                    }
                }
            }
            NodeKind::Search => NodeBody::Search {
                placeholder: Some("Search".to_string()),
            },
            NodeKind::Table => NodeBody::Table { columns: None },
            NodeKind::Divider => NodeBody::Divider,
        }
    }

    pub fn add_node(&mut self, kind: NodeKind) -> Result<String, StudioError> {
        let id = self.next_node_id(kind);
        let rect = self.find_free_rect(kind);
        let body = self.default_body(kind);
        self.push_undo_snapshot();
        self.coalesce_key = None;
        self.drag = None;
        self.preview = None;
        self.screen.nodes.push(Node::new(id.clone(), rect, body));
        self.selection = Some(id.clone());
        self.refresh_diagnostics();
        Ok(id)
    }

    pub fn delete_selected(&mut self) -> Result<(), StudioError> {
        let Some(id) = self.selection.clone() else {
            return Ok(());
        };
        if self.screen.node(&id).is_none() {
            return Err(StudioError::NodeNotFound { id });
        }
        self.push_undo_snapshot();
        self.coalesce_key = None;
        self.drag = None;
        self.preview = None;
        self.screen.nodes.retain(|node| node.id != id);
        self.selection = None;
        self.refresh_diagnostics();
        Ok(())
    }

    pub fn duplicate_selected(&mut self) -> Result<String, StudioError> {
        let Some(id) = self.selection.clone() else {
            return Err(StudioError::NodeNotFound { id: String::new() });
        };
        let Some(node) = self.screen.node(&id).cloned() else {
            return Err(StudioError::NodeNotFound { id });
        };
        let new_id = self.next_node_id(node.kind());
        let shifted = Rect::new(node.rect.x + 1, node.rect.y + 1, node.rect.w, node.rect.h);
        let rect = clamp_rect_to(shifted, node.kind(), STUDIO_COLS, STUDIO_MAX_ROWS);
        self.push_undo_snapshot();
        self.coalesce_key = None;
        self.drag = None;
        self.preview = None;
        self.screen
            .nodes
            .push(Node::new(new_id.clone(), rect, node.body.clone()));
        self.selection = Some(new_id.clone());
        self.refresh_diagnostics();
        Ok(new_id)
    }

    fn require_node(&self, id: &str) -> Result<Node, StudioError> {
        self.screen
            .node(id)
            .cloned()
            .ok_or_else(|| StudioError::NodeNotFound { id: id.to_string() })
    }

    fn require_node_kind(&self, id: &str, expected: NodeKind) -> Result<Node, StudioError> {
        let node = self.require_node(id)?;
        if node.kind() != expected {
            return Err(StudioError::WrongNodeKind { id: id.to_string() });
        }
        Ok(node)
    }

    pub fn set_screen_title(&mut self, title: String) {
        if self.screen.title == title {
            return;
        }
        self.begin_mutation(Some("screen:title".to_string()));
        self.screen.title = title;
        self.refresh_diagnostics();
    }

    pub fn set_node_text(&mut self, id: &str, text: String) -> Result<(), StudioError> {
        let node = self.require_node(id)?;
        let current = match &node.body {
            NodeBody::Heading { text } | NodeBody::Text { text } => text.clone(),
            _ => return Err(StudioError::WrongNodeKind { id: id.to_string() }),
        };
        if current == text {
            return Ok(());
        }
        self.begin_mutation(Some(format!("node:{id}:text")));
        if let Some(node) = self.screen.node_mut(id) {
            match &mut node.body {
                NodeBody::Heading { text: value } | NodeBody::Text { text: value } => {
                    *value = text;
                }
                _ => {}
            }
        }
        self.refresh_diagnostics();
        Ok(())
    }

    pub fn set_field_binding(
        &mut self,
        id: &str,
        field: String,
        label: Option<String>,
    ) -> Result<(), StudioError> {
        let node = self.require_node_kind(id, NodeKind::Field)?;
        let label = label.filter(|value| !value.trim().is_empty());
        let current_field = match &node.body {
            NodeBody::Field { field, .. } => field.clone(),
            _ => unreachable!(),
        };
        let current_label = match &node.body {
            NodeBody::Field { label, .. } => label.clone(),
            _ => unreachable!(),
        };
        if current_field == field && current_label == label {
            return Ok(());
        }
        self.begin_mutation(Some(format!("node:{id}:binding")));
        if let Some(node) = self.screen.node_mut(id) {
            if let NodeBody::Field {
                field: current_field,
                label: current_label,
            } = &mut node.body
            {
                *current_field = field;
                *current_label = label;
            }
        }
        self.refresh_diagnostics();
        Ok(())
    }

    pub fn set_button_label(&mut self, id: &str, label: String) -> Result<(), StudioError> {
        let node = self.require_node_kind(id, NodeKind::Button)?;
        if let NodeBody::Button { label: current, .. } = &node.body {
            if *current == label {
                return Ok(());
            }
        }
        self.begin_mutation(Some(format!("node:{id}:button-label")));
        if let Some(node) = self.screen.node_mut(id) {
            if let NodeBody::Button { label: current, .. } = &mut node.body {
                *current = label;
            }
        }
        self.refresh_diagnostics();
        Ok(())
    }

    pub fn set_button_action(&mut self, id: &str, action: String) -> Result<(), StudioError> {
        let node = self.require_node_kind(id, NodeKind::Button)?;
        if let NodeBody::Button {
            action: current, ..
        } = &node.body
        {
            if *current == action {
                return Ok(());
            }
        }
        self.begin_mutation(Some(format!("node:{id}:button-action")));
        if let Some(node) = self.screen.node_mut(id) {
            if let NodeBody::Button {
                action: current, ..
            } = &mut node.body
            {
                *current = action;
            }
        }
        self.refresh_diagnostics();
        Ok(())
    }

    pub fn set_search_placeholder(
        &mut self,
        id: &str,
        placeholder: String,
    ) -> Result<(), StudioError> {
        let node = self.require_node_kind(id, NodeKind::Search)?;
        if let NodeBody::Search {
            placeholder: current,
        } = &node.body
        {
            if current.as_deref() == Some(placeholder.as_str()) {
                return Ok(());
            }
        }
        self.begin_mutation(Some(format!("node:{id}:search-placeholder")));
        if let Some(node) = self.screen.node_mut(id) {
            if let NodeBody::Search {
                placeholder: current,
            } = &mut node.body
            {
                *current = Some(placeholder);
            }
        }
        self.refresh_diagnostics();
        Ok(())
    }

    pub fn set_table_columns(
        &mut self,
        id: &str,
        columns: Option<Vec<String>>,
    ) -> Result<(), StudioError> {
        let node = self.require_node_kind(id, NodeKind::Table)?;
        if let NodeBody::Table { columns: current } = &node.body {
            if *current == columns {
                return Ok(());
            }
        }
        self.begin_mutation(Some(format!("node:{id}:table-columns")));
        if let Some(node) = self.screen.node_mut(id) {
            if let NodeBody::Table { columns: current } = &mut node.body {
                *current = columns;
            }
        }
        self.refresh_diagnostics();
        Ok(())
    }

    fn page_pixel_bounds(&self, metrics: &CanvasMetrics) -> (f32, f32, f32, f32) {
        let top = metrics.origin_y - metrics.scroll_y;
        (
            metrics.origin_x,
            top,
            metrics.page_width,
            self.page_height_px(),
        )
    }

    fn inside_page(&self, pointer: PointerPx, metrics: &CanvasMetrics) -> bool {
        if metrics.page_width <= 0.0 {
            return false;
        }
        let (x, y, w, h) = self.page_pixel_bounds(metrics);
        pointer.x >= x && pointer.x < x + w && pointer.y >= y && pointer.y < y + h
    }

    fn page_pointer(&self, pointer: PointerPx, metrics: &CanvasMetrics) -> (f32, f32) {
        (
            pointer.x - metrics.origin_x,
            pointer.y - metrics.origin_y + metrics.scroll_y,
        )
    }

    pub fn pointer_down(&mut self, pointer: PointerPx, metrics: &CanvasMetrics) -> PointerOutcome {
        if self.drag.is_some() {
            self.cancel_pointer();
            return PointerOutcome::Cancelled;
        }
        if !self.inside_page(pointer, metrics) {
            return PointerOutcome::None;
        }
        let cell_w = metrics.cell_w();
        let (px, py) = self.page_pointer(pointer, metrics);

        if let Some(selected_id) = self.selection.clone() {
            if let Some(node) = self.screen.node(&selected_id).cloned() {
                if let Some(handle) = hit_handle(&node, px, py, cell_w) {
                    self.coalesce_key = None;
                    self.drag = Some(ActiveDrag {
                        node_id: selected_id.clone(),
                        mode: ActiveDragMode::Resize(handle),
                        start_rect: node.rect,
                        grab_dx: 0.0,
                        grab_dy: 0.0,
                    });
                    self.preview = Some(DragPreview {
                        node_id: Some(selected_id),
                        mode: DragModeKind::Resize(handle),
                        rect: node.rect,
                    });
                    return PointerOutcome::DragStarted;
                }
            }
        }

        let hit = self
            .screen
            .nodes
            .iter()
            .rev()
            .find(|node| point_in_rect(px, py, node.rect, cell_w))
            .cloned();
        if let Some(node) = hit {
            self.selection = Some(node.id.clone());
            self.coalesce_key = None;
            let node_x = node.rect.x as f32 * cell_w;
            let node_y = node.rect.y as f32 * STUDIO_ROW_HEIGHT_PX;
            self.drag = Some(ActiveDrag {
                node_id: node.id.clone(),
                mode: ActiveDragMode::Move,
                start_rect: node.rect,
                grab_dx: px - node_x,
                grab_dy: py - node_y,
            });
            self.preview = Some(DragPreview {
                node_id: Some(node.id),
                mode: DragModeKind::Move,
                rect: node.rect,
            });
            return PointerOutcome::DragStarted;
        }

        self.selection = None;
        self.coalesce_key = None;
        PointerOutcome::Selected(None)
    }

    pub fn pointer_move(&mut self, pointer: PointerPx, metrics: &CanvasMetrics) {
        let Some(drag) = self.drag.clone() else {
            return;
        };
        let Some(node) = self.screen.node(&drag.node_id).cloned() else {
            self.cancel_pointer();
            return;
        };
        if metrics.page_width <= 0.0 {
            return;
        }
        let cell_w = metrics.cell_w();
        let (px, py) = self.page_pointer(pointer, metrics);
        let rect = match drag.mode {
            ActiveDragMode::Move => {
                let raw_x = ((px - drag.grab_dx) / cell_w).round() as i32;
                let raw_y = ((py - drag.grab_dy) / STUDIO_ROW_HEIGHT_PX).round() as i32;
                clamp_rect_to(
                    Rect::new(raw_x, raw_y, drag.start_rect.w, drag.start_rect.h),
                    node.kind(),
                    STUDIO_COLS,
                    STUDIO_MAX_ROWS,
                )
            }
            ActiveDragMode::Resize(handle) => {
                let col = (px / cell_w).round() as i32;
                let row = (py / STUDIO_ROW_HEIGHT_PX).round() as i32;
                let min = min_size(node.kind());
                let mut w = drag.start_rect.w;
                let mut h = drag.start_rect.h;
                match handle {
                    ResizeHandle::East => w = col - drag.start_rect.x,
                    ResizeHandle::South => h = row - drag.start_rect.y,
                    ResizeHandle::SouthEast => {
                        w = col - drag.start_rect.x;
                        h = row - drag.start_rect.y;
                    }
                }
                let max_w = STUDIO_COLS - drag.start_rect.x;
                let max_h = STUDIO_MAX_ROWS - drag.start_rect.y;
                w = w.max(min.w).min(max_w);
                h = h.max(min.h).min(max_h);
                let clamped = Rect::new(drag.start_rect.x, drag.start_rect.y, w, h);
                clamp_rect_to(clamped, node.kind(), STUDIO_COLS, STUDIO_MAX_ROWS)
            }
        };
        let mode = match drag.mode {
            ActiveDragMode::Move => DragModeKind::Move,
            ActiveDragMode::Resize(handle) => DragModeKind::Resize(handle),
        };
        self.preview = Some(DragPreview {
            node_id: Some(drag.node_id),
            mode,
            rect,
        });
    }

    pub fn pointer_up(&mut self, pointer: PointerPx, metrics: &CanvasMetrics) -> PointerOutcome {
        let Some(drag) = self.drag.clone() else {
            return PointerOutcome::None;
        };
        if !self.inside_page(pointer, metrics) {
            self.cancel_pointer();
            return PointerOutcome::Cancelled;
        }
        self.pointer_move(pointer, metrics);
        let Some(preview) = self.preview.clone() else {
            self.cancel_pointer();
            return PointerOutcome::Cancelled;
        };
        self.drag = None;
        self.preview = None;
        self.coalesce_key = None;
        if preview.rect == drag.start_rect {
            return PointerOutcome::Selected(self.selection.clone());
        }
        self.push_undo_snapshot();
        if let Some(node) = self.screen.node_mut(&drag.node_id) {
            *node.rect_mut() = preview.rect;
        }
        self.refresh_diagnostics();
        PointerOutcome::Committed
    }

    pub fn cancel_pointer(&mut self) {
        self.drag = None;
        self.preview = None;
        self.coalesce_key = None;
    }
}
