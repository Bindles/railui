# 04 — Studio builder

Labels: **verified** = checked against a source in this workspace or local GPUI source; **decision** = fixed or proposed here; **estimate** = sizing, not a promise. Sources: `docs/roadmap/00-outline.md`; GPUI 0.3.0 examples and source under `~/.cargo/registry/src/index.crates.io-*/gpui-0.3.0` (`examples/painting.rs`, `examples/input.rs`, `src/interactive.rs`, `src/window.rs`).

## 1.0 scope

**In scope [decision]:** one `railui-studio` window; open a project folder; pick among screens in `screens/*.json`; seven node kinds; single selection; drag to move; three resize handles; grid snap with clamping and minimum sizes; add (palette click), delete, duplicate; property inspector; bounded undo/redo; dirty state; atomic save; reload/discard; external-change conflict handling; restore the last opened screen.

**Out of scope for 1.0 [decision]:** multi-select, marquee selection, rotation, z-order commands (z-order is array order), groups, alignment guides (grid lines only), palette drag-to-canvas (palette click adds a node; existing nodes are dragged), editing schema/resources, editing `grid`, creating or deleting screen files, simultaneous multi-window editing, close-window prompts, multi-user merge.

**Done when [decision]:** a user can open a project, add and arrange nodes on the canvas, edit their properties, undo/redo, save, quit, reopen on the same screen, and see the saved files rendered by `railui dev`. All state behavior is covered by headless tests; the GPUI layer only maps input and paints state.

## Design

### Window

```
+--------------------------------------------------------------------------+
| Top bar (48px): screen picker | title | Undo Redo | Save | Dirty badge   |
+------------+-----------------------------------------------+-------------+
| Left 240px | Center: scrollable 24-column canvas           | Right 300px |
|  Screens   |   page = width / 24 per column, 32px rows     |  Inspector  |
|  Components|   grid lines, nodes, selection, handles       |  ---------  |
|  Layers    |   ghost rectangle while dragging              |  Diagnostics|
+------------+-----------------------------------------------+-------------+
| Status bar (28px): file path | saved/dirty | last message / conflict     |
+--------------------------------------------------------------------------+
```

- **Screens** lists valid screen files sorted by `screen.id`. Clicking a screen calls `switch_screen`; while dirty, the click is refused and the status bar says to save or discard.
- **Components** has one button per node kind. Clicking calls `add_node(kind)`, which places the node at the first free grid slot.
- **Layers** lists nodes topmost first (reverse `nodes` order) and selects a node on click.
- **Canvas** draws nodes in `nodes` order, so the last node is on top. Nodes may overlap. The canvas is the only place that maps pointer pixels to grid cells.
- **Inspector** edits the selected node, or screen title when nothing is selected. It shows validation errors. Save stays enabled for dirty screens but refuses to write while errors exist, showing the diagnostics.
- **Top bar**: Previous/Next screen buttons, Undo, Redo, Save, Discard, Reload (only when clean). Screen picker is a list, not a dropdown widget, to avoid new popover code in 1.0.
- **Restore**: `open(project_dir, requested)` picks `requested` if present, else `.railui/studio.json.last_screen` if still present, else the first screen sorted by id. Each successful open or switch writes `.railui/studio.json`; failure to write it is non-fatal.

### Grid, canvas and pointer rules

- Grid is fixed by the outline: 24 columns, 32 px rows. `screen.grid` must be `{cols: 24, row_height: 32}`; Studio never changes it.
- Canvas metrics are explicit and passed into `StudioState`: `origin_x/origin_y` are the page top-left in window pixels, `page_width` is the page width in pixels, `scroll_y` is the vertical scroll offset. `cell_w = page_width / 24`. No horizontal scrolling.
- Cell for a pointer: `col = floor((px - origin_x) / cell_w)`, `row = floor((py - origin_y + scroll_y) / 32)`.
- Max page rows are 120 (3840 px). All moves and resizes clamp to `0..24` columns and `0..120` rows. Default page height is `max(20, max(node.y + node.h) + 2)` rows.
- Hit test order on pointer down: (1) if there is a selection, its three handles `East`, `South`, `SouthEast` (10 px hit area in pixels; East = right edge middle, South = bottom edge middle, SouthEast = bottom-right corner); (2) nodes in reverse order (topmost first); (3) empty canvas clears selection.
- **Move**: pointer down on a node body selects it and starts a move drag. Preserve the grab offset inside the node so the node does not jump: `new_x = round((px - grab_dx) / cell_w)`, `new_y = round((py - grab_dy + scroll_y) / 32)`, then clamp so the whole node stays in bounds. The screen is not changed during the drag; a preview rect is exposed. On pointer up, the move is committed with one undo snapshot. A click with no cell change only selects.
- **Resize**: only East, South, and SouthEast handles. Top-left stays fixed. New width/height come from the pointer and clamp to kind minimums, the 24-column boundary, and 120 rows. Preview during drag; commit once on pointer up. No change on commit means no history entry.
- **Add**: `add_node(kind)` scans rows from 0 upward and columns 0..=(24 - w) in steps of 1 for the first default-size rect that does not overlap an existing node. If none fits, it appends at `(0, max_bottom)` (clamped to 120 rows). Id is `<kind>-<n>`, smallest positive `n` not currently used. The new node is selected, in history, and dirty.
- **Delete** removes the selected node and clears selection. **Duplicate** creates a copy with a fresh id, identical properties (column list included), and origin shifted by `+1 column, +1 row`, clamped; overlap is allowed. It selects the copy.
- **Undo/redo** restores `Screen` plus selection. It never selects a missing node. History stores the last 64 snapshots; a new edit clears redo. Undo and redo do not write disk.
- **Pointer leaving the canvas** cancels the drag and keeps the screen unchanged. `pointer_up` outside the canvas cancels as well.
- **Keyboard** (handled in GPUI, not state): Ctrl+S = save, Ctrl+Z = undo, Ctrl+Shift+Z / Ctrl+Y = redo, Delete/Backspace = delete selected when no text field has focus, Escape = cancel drag then clear selection. Arrow-key nudge is not in 1.0.

### Dirty state, history coalescing, save and reload

- **Dirty** is computed by comparing the canonical pretty JSON of the current screen with `saved_json` (the bytes last loaded or saved). Undo back to the saved state therefore clears dirty. Selection changes never dirty the screen.
- **Text coalescing**: consecutive text edits to the same property (screen title, node text, label, action, field name, placeholder) share one undo step. The first edit in a run pushes a snapshot; later edits apply without pushing. Selection change, drag start, save, undo/redo, screen switch, and a different property key reset the coalesce key. Non-text edits never coalesce.
- **Save** validates first, then writes pretty JSON (two-space indent, original key order of the structs, one trailing newline) to a temp file in the same directory and renames it over the target. It updates `saved_json`, clears the coalesce key, and writes the last-screen config. Validation failure or conflict leaves disk untouched and state dirty.
- **On disk** the file must stay at `screens/<resource.table>.<kind>.json`. A loaded screen whose id/file name does not follow that rule is an error; Studio does not rename files.
- **External changes**: before save and on a 300 ms GPUI poll, compare the file bytes with `disk_json` (the last bytes seen on disk). If different: when clean, reload automatically (fresh screen, no undo history); when dirty, set `DiskStatus::Conflict`. A normal `save` while conflicted returns an error; the UI offers **Overwrite** (`save_overwrite`) and **Discard** (`discard_changes`). This prevents silent loss of external edits.
- **Reload** is a manual action for clean state; while dirty, use Discard. Discard re-reads disk, clears history, selection, conflict flag, and coalesce key.
- **Closing with unsaved changes** does not prompt in 1.0; the dirty badge is the only warning. Documented limitation.

### Preview rendering

Studio shares the renderer from `railui-ui` but uses **preview mode**: each node is drawn with its real label, control shape, and mock content inside the node's pixel bounds (for example, a table header with field labels and three mock rows; inputs are non-interactive). GPUI hitboxes for nodes are handled by the canvas container, not by the preview widgets, so preview controls must not consume pointer events. The canvas adds: grid lines, optional node kind/id caption, 2 px accent outline around the selected node (drawn last, above nodes), and three 10 px handle squares. Drag preview draws a translucent ghost rect plus the snapped target outline. No data or Rust actions execute in Studio.

## Contracts

### Core types assumed from `railui-core`

Studio imports, and never redefines, these serde shapes. `Node` is an internally tagged enum with `#[serde(tag = "kind", rename_all = "snake_case")]`, so JSON matches the outline.

```rust
pub struct Rect { pub x: u16, pub y: u16, pub w: u16, pub h: u16 }
pub struct Grid { pub cols: u16, pub row_height: u16 }
#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind { Heading, Text, Field, Button, Search, Table, Divider }
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenKind { List, New, Edit }

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Node {
    Heading { id: String, rect: Rect, text: String },
    Text { id: String, rect: Rect, text: String },
    Field { id: String, rect: Rect, field: String, #[serde(default, skip_serializing_if = "Option::is_none")] label: Option<String> },
    Button { id: String, rect: Rect, label: String, action: String },
    Search { id: String, rect: Rect, placeholder: String },
    Table { id: String, rect: Rect, #[serde(default, skip_serializing_if = "Option::is_none")] columns: Option<Vec<String>> },
    Divider { id: String, rect: Rect },
}
```

`Screen` fields: `version` (1), `id`, `kind`, `resource`, `title`, `grid`, `nodes: Vec<Node>`. Helpers required from core: `Node::id()`, `Node::kind()`, `Node::rect()`, `Node::rect_mut()`, `Node::min_size()` (table below), `Screen::validate(&Schema) -> Vec<ValidationIssue>`, and `Schema::load`/`Screen::load` JSON helpers. `ValidationIssue { severity: Error|Warning, node_id: Option<String>, field: Option<String>, message: String }`.

`ScreenKind::New` and `Edit` serialize as `"new"` and `"edit"`. File name is `screens/<resource.table>.<kind>.json`; screen id is `<resource.table>.<kind>`. Example: `{ "version": 1, "id": "posts.list", "kind": "list", "resource": "Post", "title": "Posts", "grid": { "cols": 24, "row_height": 32 }, "nodes": [...] }`.

Node defaults and limits:

| Kind | Min (outline) | Default size | Default properties |
|---|---|---|---|
| heading | 4x1 | 8x1 | `text = "Heading"` |
| text | 3x1 | 8x2 | `text = "Text"` |
| field | 4x2 | 8x2 | `field` = first non-system field of the resource (or `""` if none), `label = None` |
| button | 3x2 | 4x2 | list screen: `label = "New"`, `action = "new_record"`; new/edit: `label = "Save"`, `action = "save_record"` |
| search | 4x2 | 8x2 | `placeholder = "Search"` |
| table | 8x4 | 22x12 | `columns = None` (use `in_list` fields at runtime) |
| divider | 2x1 | 22x1 | none |

### Runtime-independent state API

All types below live in `railui-studio::state` (no GPUI imports). GPUI code may only call this API for logic.

```rust
pub const STUDIO_HISTORY_LIMIT: usize = 64;
pub const STUDIO_MAX_ROWS: u16 = 120;
pub const STUDIO_HANDLE_HIT_PX: f32 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerPx { pub x: f32, pub y: f32 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasMetrics {
    pub origin_x: f32,      // window px of page left
    pub origin_y: f32,      // window px of page top (before scroll offset)
    pub page_width: f32,    // px width of the 24-column page
    pub scroll_y: f32,      // vertical scroll offset of the canvas viewport
}
impl CanvasMetrics {
    pub fn cell_w(&self) -> f32;
    pub fn cell_at(&self, p: PointerPx) -> (i32, i32); // floor column, floor row
    pub fn rect_px(&self, r: Rect) -> (f32, f32, f32, f32); // x, y, w, h relative to viewport top-left (origin_y - scroll_y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeHandle { East, South, SouthEast }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragModeKind { Move, Resize(ResizeHandle), Add(NodeKind) }

#[derive(Clone, Debug, PartialEq)]
pub struct DragPreview {
    pub node_id: Option<String>,       // existing node, or None for an Add preview
    pub mode: DragModeKind,            // Move | Resize(ResizeHandle) | Add(NodeKind)
    pub rect: Rect,                    // clamped, snapped preview rect
    pub is_new: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PointerOutcome { None, Selected(Option<String>), DragStarted, Committed, Cancelled }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskStatus { Unchanged, Reloaded, Conflict }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenEntry { pub id: String, pub title: String, pub kind: ScreenKind, pub resource: String, pub path: std::path::PathBuf }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StudioError {
    Io { path: std::path::PathBuf, message: String },
    Json { path: std::path::PathBuf, message: String },
    Core(String),
    NoScreens { screens_dir: std::path::PathBuf },
    ScreenNotFound { id: String },
    UnsavedChanges,
    ExternalChange,
    Validation(Vec<railui_core::ValidationIssue>),
    NodeNotFound { id: String },
    WrongNodeKind { id: String },
}

pub struct StudioState { /* private fields: project_dir, schema, entries, screen, screen_path,
    selection, drag, undo_stack, redo_stack, coalesce_key, saved_json, disk_json,
    disk_conflict, last_screen_config */ }

impl StudioState {
    pub fn open(project_dir: impl AsRef<std::path::Path>, requested_screen: Option<&str>) -> Result<Self, StudioError>;
    pub fn project_dir(&self) -> &std::path::Path;
    pub fn schema(&self) -> &railui_core::Schema;
    pub fn screens(&self) -> &[ScreenEntry];
    pub fn screen(&self) -> &railui_core::Screen;
    pub fn screen_path(&self) -> &std::path::Path;
    pub fn selection(&self) -> Option<&str>;
    pub fn selected_node(&self) -> Option<&railui_core::Node>;
    pub fn drag_preview(&self) -> Option<&DragPreview>;
    pub fn is_dirty(&self) -> bool;
    pub fn disk_status(&self) -> DiskStatus; // current conflict state (Unchanged when no conflict)
    pub fn diagnostics(&self) -> &[railui_core::ValidationIssue];
    pub fn can_undo(&self) -> bool;
    pub fn can_redo(&self) -> bool;

    pub fn select(&mut self, id: Option<&str>);
    pub fn switch_screen(&mut self, screen_id: &str) -> Result<(), StudioError>;
    pub fn reload_if_clean(&mut self) -> Result<DiskStatus, StudioError>;
    pub fn poll_external_change(&mut self) -> Result<DiskStatus, StudioError>;
    pub fn discard_changes(&mut self) -> Result<(), StudioError>;
    pub fn save(&mut self) -> Result<std::path::PathBuf, StudioError>;
    pub fn save_overwrite(&mut self) -> Result<std::path::PathBuf, StudioError>;
    pub fn undo(&mut self) -> bool;
    pub fn redo(&mut self) -> bool;

    pub fn add_node(&mut self, kind: NodeKind) -> Result<String, StudioError>;
    pub fn delete_selected(&mut self) -> Result<(), StudioError>;
    pub fn duplicate_selected(&mut self) -> Result<String, StudioError>;

    pub fn pointer_down(&mut self, pointer: PointerPx, metrics: &CanvasMetrics) -> PointerOutcome;
    pub fn pointer_move(&mut self, pointer: PointerPx, metrics: &CanvasMetrics);
    pub fn pointer_up(&mut self, pointer: PointerPx, metrics: &CanvasMetrics) -> PointerOutcome;
    pub fn cancel_pointer(&mut self);

    pub fn set_screen_title(&mut self, title: String);
    pub fn set_node_text(&mut self, id: &str, text: String) -> Result<(), StudioError>;        // heading/text
    pub fn set_field_binding(&mut self, id: &str, field: String, label: Option<String>) -> Result<(), StudioError>;
    pub fn set_button_label(&mut self, id: &str, label: String) -> Result<(), StudioError>;
    pub fn set_button_action(&mut self, id: &str, action: String) -> Result<(), StudioError>;
    pub fn set_search_placeholder(&mut self, id: &str, placeholder: String) -> Result<(), StudioError>;
    pub fn set_table_columns(&mut self, id: &str, columns: Option<Vec<String>>) -> Result<(), StudioError>;
}
```

Notes on the contract:

- `DragModeKind` is the serializable logic enum `Move | Resize(ResizeHandle) | Add(NodeKind)`; the internal drag struct also stores pointer start, grab offsets, and the unclamped start rect. Only `DragPreview` is exposed.
- `switch_screen` validates the target id, refuses if dirty (`UnsavedChanges`), loads the file, resets selection, drag, history, coalesce key and conflict state, and writes `last_screen`.
- `reload_if_clean` returns `Reloaded` when bytes on disk differ from `disk_json`, and is a no-op when equal. `poll_external_change` is the same except that when dirty it sets and returns `Conflict` without changing the screen. `discard_changes` always reloads from disk and clears dirty/conflict/history.
- `save` returns `ExternalChange` if disk bytes differ from `disk_json`; `save_overwrite` skips that check. Both still validate. After a successful write, both set `disk_json` and `saved_json` to the new bytes, clear conflict, and update `ScreenEntry.title`.
- `pointer_down` outside the page (or while another drag is active) cancels/no-ops. `pointer_move` without a drag only updates nothing. `pointer_up` commits only moves/resizes whose rect changed; a new selected node from a plain click is not dirty.
- Property setters return `NodeNotFound`/`WrongNodeKind` for mismatched ids and never panic. `set_table_columns(Some(vec![]))` is stored as given; validation rejects an explicit empty list. `set_field_binding` with a label of `Some("")` normalizes to `None`.
- `StudioState` is single-threaded (`!Send` allowed). No globals, no clock dependency, deterministic ids and placement. Atomic save uses `tempfile`-style sibling file + `fs::rename`; tests run on a tempdir.

### GPUI event mapping (no logic in GPUI)

`StudioApp` is one GPUI entity holding `StudioState`, the latest `CanvasMetrics`, and inspector text buffers. All handlers call state and then `cx.notify()`.

- Root renders a column: top bar, main row (`left panel`, canvas area, `inspector`), status bar. Fixed widths: left 240 px, right 300 px, top 48 px, status 28 px. Canvas area is scrollable vertically; page width = canvas viewport width minus 32 px padding, capped at 1100 px. Measure the page origin from the canvas element's prepaint bounds and pass `scroll_y` from the scroll handle into `CanvasMetrics`.
- Canvas listeners go on the full-size page/canvas container, not on individual nodes: `.on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))`, `.on_mouse_move(...)`, `.on_mouse_up(...)`, `.on_mouse_up_out(...)` (cancel). `MouseDownEvent`/`MouseUpEvent`/`MouseMoveEvent` use window coordinates in `event.position`, so convert `x`/`y` to `f32` and call `state.pointer_down/move/up` or `cancel_pointer`. **Verified [GPUI]:** `MouseMoveEvent.position` is window coordinates (`src/interactive.rs` lines 494-503) and there is pointer capture in `window.capture_pointer(hitbox_id)` (`src/window.rs` lines 4128-4140). Use pointer capture while a drag is active, or a `window.on_mouse_event` listener, so moves outside the canvas still arrive; on release the capture ends. If capture is awkward, cancelling on `on_mouse_up_out` is the safe fallback. The GPUI card must confirm the exact capture call.
- Preview nodes are rendered with `railui-ui` preview helpers at `metrics.rect_px(node.rect())`. Grid lines are drawn with GPUI `canvas` or plain divs. Draw the `drag_preview` ghost after nodes but before selection overlay; draw selected outline and handles last. Handles are painted for the selected node only; hit testing lives in `StudioState`.
- Palette buttons call `add_node(kind)`; screen entries call `switch_screen` and ignore the error while dirty (show the message); layers call `select`; Undo/Redo/Save/Discard/Reload call the matching methods. Overwrite appears only when `disk_status() == Conflict`.
- Inspector inputs call the corresponding setters on every change (the state coalesces undo). Field binding uses resource-field chips or a cycle button; button action shows five reserved-action chips plus a text input; table columns shows a "Default (list fields)" toggle and one toggle chip per resource field. Disable Save while validation has errors and list the diagnostics with node ids in the inspector.
- Keyboard: register GPUI actions and bindings in the `"Studio"` key context; text inputs must keep their own context so Backspace/Delete edits text instead of deleting nodes. Test the binding precedence, or gate Delete/Backspace on "no text input focused" via `window.focused()`.
- Disk polling: a GPUI timer or spawned loop every 300 ms calls `poll_external_change()` and `cx.notify()` when it returns `Reloaded` or `Conflict`.
- Launch: `railui-studio [PROJECT_DIR] [--screen <id>]`; `railui studio` in the CLI forwards to the same library entry (`railui_studio::run(project_dir, screen)`). Missing project dir defaults to `.`.

## Implementation plan

Integrator owns root `Cargo.toml`, `crates/railui-studio/Cargo.toml`, and shared contracts. Cards own only the listed files.

| Card | Work | Owns | Depends on | Acceptance |
|---|---|---|---|---|
| ST1 `studio-state` | Core grid/pointer rules, defaults, history/coalescing, validation calls, atomic save, disk polling, config restore; unit tests | `crates/railui-studio/src/state.rs`, `crates/railui-studio/src/lib.rs`, `crates/railui-studio/tests/state.rs` | `railui-core` types + `validate_screen` | `cargo test -p railui-studio --lib` and `--test state` exit 0 |
| ST2 `studio-ui` | GPUI window, layout, toolbar, screen/palette/layer panels, canvas painting, pointer-to-state mapping, inspector, keybindings, disk poll, `run()` | `crates/railui-studio/src/app.rs`, `crates/railui-studio/src/main.rs`, `crates/railui-studio/src/canvas.rs`, `crates/railui-studio/src/panels.rs` | ST1 contract; `railui-ui` preview widgets + text input | `cargo check -p railui-studio` exits 0; launch smoke opens and stays alive |
| ST3 `studio-docs-smoke` | Studio guide, state/JSON examples, launch smoke script, manual checklist | `docs/studio.md`, `scripts/smoke-studio.sh` | ST1, ST2 | Guide commands accurate; `scripts/smoke-studio.sh` exit 0 when a display is present |

ST1 and ST2 may run in parallel only after the `StudioState` signatures above are committed as compiling stubs by the integrator. ST2 must report any required state API change instead of editing ST1 files. Cargo manifest edits are integrator-only.

## Acceptance checks

Headless, run from the workspace root after ST1:

1. `cargo test -p railui-studio --lib` exits 0. Required tests in `state.rs` / `tests/state.rs`:
   - open precedence (requested > last_screen config > first sorted), screen list sorted, config written on open/switch, non-fatal config write failure;
   - JSON round-trip of a `posts.list` screen, pretty save with two-space indent + trailing newline, temp file gone, file path `screens/posts.list.json`; strict parse error leaves current screen intact;
   - default nodes for all seven kinds match the table, deterministic ids, first-free-slot avoids overlap, deletion then add reuses the freed id number;
   - hit testing picks selected handles first, then topmost node (reverse order), then clears on empty canvas;
   - move drag previews without mutating `screen()` or dirty; commit produces one undo entry; clamp left/right/top/bottom; same-cell release adds no history and does not dirty;
   - East/South/SouthEast resize respects min sizes and 24x120 bounds; undo restores; no history for unchanged resize;
   - duplicate id/offset/clamping, delete clears selection, undo after delete restores node and selection;
   - history bounded at 64 (70 edits → 64 undos max), redo cleared by a new edit;
   - five consecutive `set_node_text` calls are one undo; changing property or calling undo resets coalescing; screen title coalesces separately;
   - save clears dirty; edit → dirty; undo back to saved bytes clears dirty; redo dirties again;
   - validation blocks save for out-of-bounds rect, below-minimum size, duplicate id, unknown field binding, unknown table column, empty heading/button label, empty explicit columns, missing resource; disk bytes unchanged; fixing errors allows save;
   - dirty `switch_screen` returns `UnsavedChanges`; save then switch works; `reload_if_clean` no-ops when unchanged and reloads clean external edits; dirty external edit returns `Conflict`; normal save returns `ExternalChange`; `save_overwrite` replaces disk; `discard_changes` restores disk and clears history/conflict;
   - generated-looking screen JSON from the outline (`search-1`, `table-1`) loads unchanged and can be edited/undone.
2. `cargo test -p railui-studio --test state` exits 0 (same matrix may be split between lib and integration tests; both commands must pass).
3. `cargo check -p railui-studio` exits 0 once ST2 lands.

Desktop smoke (requires a display; not proven by headless tests):

4. Start `cargo run -p railui-studio -- examples/shop --screen posts.list`; window opens, screen list shows project screens, canvas shows nodes and grid.
5. Select the table, drag it, resize with the SouthEast handle, add a Heading from the palette, edit its text, undo/redo, save. `screens/posts.list.json` changes with valid JSON and no temp files remain. Close and reopen; the screen opens on `posts.list` again (last-screen restore).
6. Edit the screen file externally while Studio is clean; Studio reloads within about one poll. Repeat while dirty; Studio shows a conflict and does not lose either version until Overwrite or Discard is chosen.
7. Run `railui dev` on the project and confirm the saved layout renders. This is the only check that ties Studio output to the runtime renderer; record it as verified only after it is actually observed.

Visual quality (spacing, handle visibility, text rendering, clipping) is not proven by unit tests or by launch. A screenshot review of Studio and the generated app on the Linux Wayland session is required and must be reported as unverified if not done.

## Risks and open questions

- **Outline contract additions needed [decision]:** the outline fixes node kinds and min sizes but not their JSON properties. This section proposes: `Search.placeholder` required, `Table.columns` optional and omitted when default, `Field.label` optional and omitted when absent, strict unknown-field rejection, `Rect` fields as non-negative integers `u16`, ids matching `[a-z0-9-]+`, screen id/file name `<table>.<list|new|edit>`, max 120 rows, default sizes above, and fixed grid 24x32. Core must adopt these or call out a conflict before ST1.
- **Close prompt [decision]:** closing the window with unsaved edits loses them in 1.0. Adding a confirmation dialog is deferred; the dirty badge and Save shortcut are the only guard.
- **GPUI pointer capture [estimate]:** the state API assumes pointer moves and release reach the canvas even outside it. If `window.capture_pointer` cannot be wired to a div hitbox in GPUI 0.3, fall back to `window.on_mouse_event` or cancel on leave; verify in ST2.
- **Text input focus [estimate]:** Delete/Backspace and Ctrl+Z must not fight the inspector inputs. If GPUI context scoping is unreliable, disable global Delete while a text field is focused; do not ship a shortcut that corrupts text editing.
- **Canvas scroll vs pointer mapping [estimate]:** `CanvasMetrics.scroll_y` must stay in sync with the scroll handle; a wrong offset makes drags land on the wrong row. Cover the math in state tests with non-zero `scroll_y` and verify visually in ST2.
- **Preview vs runtime drift [estimate]:** Studio preview uses mock controls while runtime renders real widgets. Keep both in `railui-ui` with shared node frame/theme code; runtime is the source of truth for field labels and table column defaults.
- **Large screens [estimate]:** freeform pages can grow to 120 rows; no canvas virtualization is planned for Studio. With a normal internal CRUD screen this should stay smooth; measure if a screen exceeds roughly 100 nodes.
- **Screen list edge cases [decision]:** invalid or unparseable screen files make startup fail with a path and message unless `--screen` names a valid one; creating/deleting screens in Studio is out of scope. Codegen owns creating default screens.
- **No multi-select or palette drag [decision]:** a user can still freeform-arrange by dragging existing nodes and add via palette click. Confirm this is acceptable for the first 1.0 cut; both are cheap follow-ups but not in this plan.
