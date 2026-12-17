# 03 — UI runtime (`railui-ui` and `railui-runtime`)

Status: research done. Labels: **verified** = observed in local source or a compiled and launched probe; **decision** = proposed contract; **estimate** = unmeasured.

## 1.0 scope

**In scope:** the GPUI wrapper, theme, shared widgets, grid-to-pixel layout, a shared preview renderer for studio, and the desktop runtime. `run_project` applies pending migrations, loads `schema.json` and `screens/*.json` through `railui-core` (`Schema`, `Resource`, `ScreenDoc`, `Node`, `NodeBody` per `01-core-and-authoring.md`), and opens the window. The runtime shows a resource sidebar, runs list screens (search, sort, paging, virtualized table, row open), runs new/edit forms (typed controls, validation, save, two-click delete), dispatches built-in and custom actions, shows errors in a banner, and reloads screen files while running.

**Out of scope:** login or users, servers, offline sync, relations, custom Rust widgets loaded at runtime, multiple windows, animations, X11-only behavior tests, macOS or Windows. Ejecting a screen to Rust is a code-generation/custom-app workflow, not a runtime renderer feature.

**Editor choice — decision:** use `gpui-component = "=1.0.0"` for text controls only (`Input`, `Textarea`, `InputState`, `TextareaState`, `Root`, `init`). Use raw GPUI for layout, absolute positioning, buttons, table rows, sidebar, banners, and the theme.

Why not a hand-written text input:
- The official `examples/input.rs` compiles (**verified**), but it is 918 lines, single-line only, and the app must bind every editing key itself. It has no textarea. CRUD forms need multi-line text (`long_text`) and reliable focus, selection, clipboard, and IME.
- `gpui-component 1.0.0` pins `gpui = "=0.3.0"` in its manifest (**verified**) and provides multi-line `Textarea` plus an editing engine with keybindings registered by its `init(cx)` (**verified** in source).
- Probe cost (**verified**): raw GPUI probe = 585 crates; adding `gpui-component` = 676 crates. Cold debug build was 38 s vs 46 s. Runtime speed and binary size impact were not measured (**estimate:** small, under a few MB and under a few ms startup).
- Pitfall (**verified**): `gpui-component` needs `gpui_component::init(cx)` before inputs exist, and the window root must be wrapped in `gpui_component::Root::new(view, window, cx)`. Without that wrapper, overlays and input plumbing are not mounted.

## Design

### Boot and window

1. `railui_ui::init(cx)` calls `gpui_component::init(cx)`.
2. The runtime starts GPUI with `gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(...)`.
3. Inside `run`, call `init(cx)`, then open one window (default 1240x800, centered) through `railui_ui::open_window`. It creates the view entity and wraps it in `Root::new(view, window, cx)`.
4. The runtime loads the project and applies pending migrations before opening the window, so load errors print to stderr with a non-zero exit. Missing screen files for one resource only show an in-app error banner.

**Verified pattern** (probe source, GPUI 0.3.0):

```rust
application().with_quit_mode(gpui::QuitMode::LastWindowClosed).run(|cx: &mut App| {
    gpui_component::init(cx);
    let bounds = Bounds::centered(None, size(px(900.), px(650.)), cx);
    cx.open_window(
        WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
        |window, cx| {
            let view = cx.new(|cx| Probe::new(window, cx));
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        },
    ).detach_and_log_err(cx);
    cx.activate(true);
});
```

### Layers

- **`railui-ui`**
  - `theme.rs`: one dark theme as a `Copy` struct of hex colors.
  - `grid.rs`: maps 24-column grid rects to pixels. Layout math only; no GPUI state.
  - `widgets.rs`: raw element helpers (button, sidebar item, section label, error banner, empty state) and thin helpers around `gpui-component` inputs.
  - `preview.rs`: draws a static look-alike for each of the seven node kinds. Studio uses it on its canvas. It never runs actions or queries data.
  - `lib.rs`: re-exports `gpui` and the needed `gpui_component` types, `init(cx)`, and `open_window`.
- **`railui-runtime`**
  - `app.rs`: `RuntimeApp` entity. Implements `Render`; owns the interactive screen renderer (sidebar, top bar, list, form, banners), input entities, and event handlers. It uses `railui-ui` for theme, grid mapping, inputs, and shared widgets.
  - `model.rs`: pure helpers with no GPUI: form text to record conversion, delete-confirm state, type checks, route labels.
  - `watch.rs`: screen-file fingerprint and change detection.
  - `actions.rs`: custom action registry and built-in action names.
  - `store.rs`: thin adapter from the runtime's data calls to `railui-data`. All SQL stays out of the UI crates.
  - `lib.rs`: public `run_project` / `try_run_project` entry points and re-exports for generated apps.

**Renderer split — decision:** avoid one generic renderer with callbacks for both runtime and studio. GPUI event handlers are tied to a concrete `Context<T>`, so a callback-generic renderer adds heavy plumbing. Studio gets `preview::render_preview_node` for static node visuals and overlays selection/drag itself. Runtime builds the interactive elements in `app.rs` using the same `Theme`, `grid_to_px`, input helpers, and base widgets. Both use the same geometry and look.

### Screen layout

- Page content is inside the app chrome (220 px sidebar + top bar). The page has a relative container. Its height is `max(node.y + node.h) * row_height + 48 px` (at least 320 px), inside a vertical scroll area for forms.
- For a content width `W`: `col_w = W / cols`, `left = x * col_w`, `width = w * col_w`, `top = y * row_height`, `height = h * row_height`. Grid units are linear, not 1-based; `x = 0` is valid. No special case for `x = 1`.
- Every node renders in an absolutely positioned box at those pixel bounds. Minimum sizes and clamping are enforced by `railui-core` and studio; the runtime trusts the validated screen and clips content inside the box.
- Node kinds:
  - `heading`: page-level heading text.
  - `text`: wrapped body text in muted color.
  - `divider`: 1 px horizontal rule, vertically centered.
  - `field`: form screens only (`NodeBody::Field`). Label above an input bound to `field`.
  - `button`: shared button; uses `label` and runs `action`.
  - `search`: list screens only. One shared search input per list screen; the first search node hosts it and uses its `placeholder` (default "Search").
  - `table`: list screens only. The first table node renders the table; extra table nodes show a visible "one table per screen" message in v1.

### List screens

- State: `query`, `sort: Option<railui_data::Sort>`, `total: u64`, page cache `HashMap<u32, Vec<railui_data::Record>>`.
- `PAGE_SIZE = 200` (valid range 1..=500). `uniform_list` gets `total as usize` as item count, so 100,000 rows are cheap because GPUI only builds visible rows (verified in the raw probe). The render closure calls `Repository::list` with `ListQuery { search: non_empty.then(|| query.clone()), sort: sort.clone(), page: Page { offset: page * 200, limit: 200 } }` once per missing page, caches the rows, then indexes into them. With synchronous local SQLite, a page fetch in the render closure is acceptable for 1.0.
- Table header is a normal flex row above the list. Clickable column headers toggle sort (first click ascending, then descending). Columns come from the table node's `columns` when present, else fields with `in_list`.
- Row height 34 px; selected row uses the accent surface; row click opens `<resource.table>.edit` for that record.
- Changing the search text or sort clears the page cache, re-queries, and requests scroll to row 0 (store a `UniformListScrollHandle` in `ListState`).
- Empty result: show "No records yet" over the empty body. Query error: banner; keep the previous rows visible if any.
- Search: subscribe to `InputEvent::Change` on the search `InputState`; re-query when it changes. No debounce in 1.0 (local SQLite; target under 50 ms). A failed refresh leaves the old query state. Codegen omits the search node when no field is searchable; if a screen still asks for search, show `DataError::SearchUnsupported` in the banner.

### Form screens

- Opening `<resource.table>.new`: build each field's control from the schema defaults (`false` for boolean, default value if present, empty string otherwise). Opening `<resource.table>.edit`: load the record by `id` and fill controls.
- Controls: `text`, `integer`, `float`, `datetime` use single-line `InputState`; `long_text` uses `TextareaState`; `boolean` uses a raw clickable checkbox row holding a `bool` in `FormState`. No date picker in 1.0; datetime help text says ISO-8601, and validation rejects bad text.
- Input entities need `&mut Window`, so create them in the event handler that opens the screen (clicks and row handlers both receive `window`). Never create entities during `render`.
- Form values are read from the input entities at save time with `state.read(cx).value()`. Boolean values live in `FormState`.
- Save: convert values by field type with `form_to_record`, then call `insert` or `update`. Local conversion errors (bad integer/float) show immediately. Store errors go through `store::map_data_error`: `DataError::Validation(Vec<FieldError>)` puts each message under its field and the summary in the banner; `Unique` and other errors go in the banner. Empty optional text becomes JSON null; empty required text is rejected by the data layer's `Required` error. On success, go to the list screen and reload it.
- Delete: first click arms confirmation ("Click delete again to confirm"); second click deletes and returns to the list. Any other action or opening another screen disarms it.
- `back`: return to the resource's list. `refresh`: reload the current record or list.

### App state and actions

- Screens are always looked up by convention: `<resource.table>.list`, `.new`, `.edit`. Files are `screens/<resource.table>.<kind>.json`; ids are `<resource.table>.<kind>`. If a screen is missing, show a banner naming the missing id and keep the sidebar usable.
- Sidebar: app name from the project folder name, one button per resource using its label/plural, active marker. The first resource opens on launch; `RAILUI_START_SCREEN` can select a screen id.
- Built-in actions: `new_record` (list → new form), `save_record` (form → store → list), `delete_record` (edit → two-click delete → list), `back` (→ list), `refresh` (reload current data).
- Custom action: look up `action` in `ActionRegistry`. Missing action shows `Unknown action: <name>` in the banner and never panics. Found action runs with `ActionContext`; `ActionOutcome::{Stay, Refresh, OpenScreen, Message}` controls the next state; `Err(msg)` shows the banner.
- Error and notice state: one visible banner at the top of the content area. New actions clear the old error. Success messages are short and optional ("Saved", "Deleted").
- Loading is synchronous for 1.0. Every store call is local SQLite and short. Any future slow work must move to a task; do not block render.

### Live reload

- `ScreenWatcher` fingerprints `screens/*.json` as `(mtime, len)` in a `BTreeMap` and reports added, removed, or changed paths. Pure and unit-testable with a temp directory.
- In watch mode (default in `run_project`) a GPUI task loops: every 100 ms call `watcher.poll()`; if it reports changes, reload all screen files. The timer pattern is verified (`cx.background_executor().timer(Duration::from_millis(250)).await` inside `cx.spawn(async move |this, cx| ...)` and `this.update(cx, ...)`).
- Good reload: swap the screen map, re-render the current route if it still exists, keep form inputs and query state, show a subtle "Screens reloaded" notice. Bad JSON: keep the last good screen map and show a parse error with the file name. Removed active screen: go to the first resource list.
- Schema changes are ignored until restart (per `01-core-and-authoring.md`). `RAILUI_NO_WATCH=1` disables the watcher for tests or production.
- Target reload time: under 200 ms with a 100 ms poll and small files (**estimate** until measured).
- First-render trace: when `RAILUI_TRACE=1`, `RuntimeApp` stores `Instant` captured before window open and prints `railui: first render in <ms> ms` to stderr once on first `Render::render`. It excludes GPU presentation; scripts use it as the cold-start marker.

### Widget and action verified facts

- `uniform_list(id, count, cx.processor(|this, range, window, cx| ...))` compiles. Inside the processor, `cx` is `&mut Context<T>`, so `cx.listener(...)` works on each row for click-to-edit. **Verified** by probe build (exit 0) and launch (stayed alive 3 s under Wayland). It was not clicked in the probe.
- `div().absolute().left(px(..)).top(px(..)).w(px(..)).h(px(..))` compiles and paints inside a `.relative()` parent. **Verified** in probe.
- Mouse drag uses `.on_mouse_down(MouseButton::Left, cx.listener(...))`, `.on_mouse_move(cx.listener(...))`, `.on_mouse_up(MouseButton::Left, cx.listener(...))`; event position is `ev.position: Point<Pixels>`. Pattern is in `examples/painting.rs` and compiled in the probe. Studio owns drag logic; runtime only needs row and button clicks.
- `.flex_grow(1.0)` requires the number in GPUI 0.3; `.flex_grow()` does not compile. **Verified** by probe error.
- GPUI **does not** ship a ready text input widget; `examples/input.rs` is a full custom view. `gpui-component`'s `InputState`/`Input`, `TextareaState`/`Textarea`, and `Button` compile and run with the pinned GPUI; the probe window stayed alive for 3 s. Visual styling was not inspected.
- Local environment: Rust and Cargo 1.100.1, Wayland plus Vulkan and xkbcommon present; `libxkbcommon-x11` missing. Only Wayland was launched. X11 compiles via feature but is unverified.

## Contracts

### Dependencies (verified in probe)

```toml
[dependencies]
gpui = "=0.3.0"
gpui_platform = { version = "=0.3.0", features = ["font-kit", "wayland", "x11"] }
gpui-component = "=1.0.0"
```

Pin all three. Only `railui-ui` lists GPUI crates directly; runtime and studio import GPUI through `railui_ui::gpui` (and `railui_ui::gpui_component`).

### `railui-ui` public API (decision; pattern verified in probe)

```rust
pub use gpui;
pub use gpui_component;

pub fn init(cx: &mut gpui::App);
pub fn open_window<V: gpui::Render + 'static>(
    cx: &mut gpui::App,
    title: impl Into<gpui::SharedString>,
    width: f32,
    height: f32,
    build: impl FnOnce(&mut gpui::Window, &mut gpui::Context<V>) -> V + 'static,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub bg: u32, pub panel: u32, pub surface: u32, pub border: u32,
    pub text: u32, pub muted: u32, pub accent: u32, pub accent_text: u32,
    pub danger: u32, pub success: u32,
}
impl Theme { pub const DARK: Self = /* slate/navy palette */; }
impl Default for Theme { fn default() -> Self { Self::DARK } }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PixelRect { pub left: f32, pub top: f32, pub width: f32, pub height: f32 }
pub fn grid_to_px(x: f32, y: f32, w: f32, h: f32, cols: f32, row_height: f32, canvas_width: f32) -> PixelRect;
pub fn page_height(max_row: f32, row_height: f32) -> f32; // (max_row * row_height + 48.0).max(320.0)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind { Primary, Secondary, Danger, Ghost }

pub fn button(id: impl Into<gpui::ElementId>, label: impl Into<gpui::SharedString>, kind: ButtonKind, theme: Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static) -> gpui::AnyElement;
pub fn error_banner(message: impl Into<gpui::SharedString>, theme: Theme) -> gpui::AnyElement;
pub fn notice_banner(message: impl Into<gpui::SharedString>, theme: Theme) -> gpui::AnyElement;
```

Input helpers live in `railui_ui::widgets` and avoid leaking GPUI-component setup into runtime/studio:

```rust
pub use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};

pub fn new_input(window: &mut Window, cx: &mut App, value: &str, placeholder: &str) -> Entity<InputState> {
    let (value, placeholder) = (value.to_owned(), placeholder.to_owned());
    cx.new(|cx| InputState::new(window, cx).default_value(value).placeholder(placeholder))
}
pub fn new_textarea(window: &mut Window, cx: &mut App, value: &str, placeholder: &str) -> Entity<TextareaState> {
    let (value, placeholder) = (value.to_owned(), placeholder.to_owned());
    cx.new(|cx| TextareaState::new(window, cx).default_value(value).placeholder(placeholder))
}
pub fn input_element(state: &Entity<InputState>) -> AnyElement { Input::new(state).cleanable(true).into_any_element() }
pub fn textarea_element(state: &Entity<TextareaState>) -> AnyElement { Textarea::new(state).into_any_element() }
pub fn input_value(state: &Entity<InputState>, cx: &App) -> String { state.read(cx).value().to_string() }
pub fn textarea_value(state: &Entity<TextareaState>, cx: &App) -> String { state.read(cx).value().to_string() }
pub fn set_input_value(state: &Entity<InputState>, value: impl Into<String>, window: &mut Window, cx: &mut App) {
    let value = value.into();
    state.update(cx, |state, cx| state.set_value(value, window, cx));
}
pub fn on_input_change<T: 'static>(cx: &mut Context<T>, state: &Entity<InputState>,
    mut f: impl FnMut(&mut T, &mut Context<T>) + 'static) -> Subscription {
    cx.subscribe(state, move |this, _state, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) { f(this, cx); }
    })
}
```

All eight helpers above compiled in the probe helper bin (`cargo check --bin helpers` exit 0): `new_input`, `new_textarea`, `input_element`, `textarea_element`, `input_value`, `textarea_value`, `on_input_change`, and the `set_input_value` body (unused warning only). **Verified** through source (`InputEvent`, `EventEmitter<InputEvent>`, `.value()`, `.set_value(Into<InputContent>)`) and compilation. The generic `open_window` wrapper itself was not compiled as a generic.

Preview contract for studio (uses `railui_core::Node` / `NodeBody` from `01-core-and-authoring.md`):

```rust
pub fn render_preview_node(node: &railui_core::Node, theme: Theme) -> gpui::AnyElement;
```

It draws the node inside a caller-sized box and adds no pointer handlers; studio's canvas owns hit testing, selection chrome, and drag. Unknown node bodies draw a visible "Unsupported" placeholder, never panic.

### Runtime public API (aligned with `01-core-and-authoring.md`)

```rust
// Generated app calls this without handling a Result (fixed seam in 01).
pub fn run_project(project_dir: impl AsRef<std::path::Path>, registry: ActionRegistry);

// Testable entry point used by run_project and integration tests.
pub fn try_run_project(
    project_dir: impl AsRef<std::path::Path>,
    registry: ActionRegistry,
    options: RunOptions,
) -> anyhow::Result<()>;

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub watch: bool,               // default true
    pub start_screen: Option<String>,
}
impl Default for RunOptions { /* watch: true, start_screen: None */ }
impl RunOptions {
    pub fn from_env() -> Self; // RAILUI_NO_WATCH=1 disables watch; RAILUI_START_SCREEN selects a screen
}
```

`run_project` calls `try_run_project` with `RunOptions::from_env()`, prints the error to stderr, and exits with code 1 on failure. `try_run_project` loads and validates schema and screens, opens `<project>/railui.db`, calls `Repository::apply_migrations(<project>/migrations)`, then starts GPUI. `railui dev` just runs `cargo run`; the app's own watcher handles screen reload. The binary must call it on the main thread.

Action contract (same shape as `01-core-and-authoring.md`):

```rust
pub struct ActionContext<'a> {
    pub project_dir: &'a Path,
    pub schema: &'a railui_core::Schema,
    pub resource_name: Option<&'a str>, // Resource.name, e.g. "Post"; None on non-resource screens
    pub record_id: Option<i64>,         // Some(id) on edit screens
}
pub enum ActionOutcome { Stay, Refresh, OpenScreen(String), Message(String) }
pub type ActionHandler = std::sync::Arc<dyn Fn(&ActionContext<'_>) -> Result<ActionOutcome, String> + Send + Sync>;
#[derive(Clone, Default)]
pub struct ActionRegistry { /* HashMap<String, ActionHandler> */ }
impl ActionRegistry {
    pub fn new() -> Self;
    pub fn register(&mut self, name: impl Into<String>, handler: impl Fn(&ActionContext<'_>) -> Result<ActionOutcome, String> + Send + Sync + 'static);
}
```

### Runtime state and store seam (aligned with `02-data.md`)

`store.rs` is the only runtime file that imports `railui-data` types. It uses the data contract directly:

```rust
pub use railui_data::{DataError, FieldError, FieldErrorCode, ListQuery, ListResult, Page, Record, Repository, Sort, SortDir};

pub struct UiError { pub message: String, pub fields: std::collections::BTreeMap<String, String> }
pub fn map_data_error(err: DataError) -> UiError;
```

- Open: `Repository::open(project_dir.join("railui.db"), schema)` then `repo.apply_migrations(&project_dir.join("migrations"))`; both errors go through `map_data_error`.
- List: `repo.list(resource.name, &ListQuery { search: (!query.trim().is_empty()).then(|| query.clone()), sort: sort.clone(), page: Page { offset, limit: 200 } })` → `ListResult { rows, total: u64 }`. `resource.name` is the schema lookup key; the repository maps it to `resource.table`.
- Form load: `repo.get(resource.name, id) -> Option<Record>`. Save: `repo.insert(resource.name, &record) -> Record` or `repo.update(resource.name, id, &record) -> Record`; send every editable field and no system fields. Delete: `repo.delete(resource.name, id) -> bool` (`false` means the row was already gone; show "already deleted" and return to the list).
- `map_data_error`: `Validation(Vec<FieldError>)` → message "Please fix the highlighted fields." and one entry per field; `Unique { field, .. }` → message `"<field> must be unique"` + field entry; all other variants → `err.to_string()`. Unit-test those three cases.

Pure runtime helpers in `model.rs` (unit-test targets):

```rust
pub fn form_to_record(
    resource: &railui_core::Resource,
    text: &std::collections::BTreeMap<String, String>,
    bools: &std::collections::BTreeMap<String, bool>,
) -> Result<railui_data::Record, Vec<railui_data::FieldError>>;
// Integer/float parse failures -> FieldErrorCode::WrongType. Empty optional text -> Null.
// Required/type/unique checks stay in railui-data and return DataError::Validation/Unique.

pub struct DeleteArm { armed_id: Option<i64> }
impl DeleteArm {
    pub fn confirm(&mut self, id: i64) -> bool; // true = perform delete now
    pub fn reset(&mut self);
}
```

`app.rs` state (fields are private):

```rust
struct RuntimeApp {
    project_dir: PathBuf,
    schema: railui_core::Schema,
    screens: std::collections::BTreeMap<String, railui_core::ScreenDoc>,
    store: RuntimeStore,                // Repository + map_data_error
    actions: ActionRegistry,
    theme: Theme,
    route: Route,                       // List(table) | New(table) | Edit(table, id)
    list: ListState,                    // query, Option<Sort>, total: u64, pages, scroll handle
    form: Option<FormState>,            // resource, record id, controls, bools, field errors
    search_input: Option<Entity<InputState>>,
    error: Option<String>, notice: Option<String>,
    delete_arm: DeleteArm,
    watcher: Option<ScreenWatcher>, watch_task: Option<Task<()>>,
    subscriptions: Vec<Subscription>,
    started: std::time::Instant, first_frame_logged: bool,
}
```

### Screen watcher (pure contract)

```rust
pub struct ScreenWatcher { /* dir, BTreeMap<PathBuf, (SystemTime, u64)> */ }
impl ScreenWatcher {
    pub fn new(dir: impl Into<PathBuf>) -> Self;
    pub fn poll(&mut self) -> Option<Vec<PathBuf>>; // None = no change; Some = added/changed/removed paths
}
```

### Action resolution table

| Action | Allowed screen | Result |
|---|---|---|
| `new_record` | list | open `<resource.table>.new` |
| `save_record` | new, edit | validate + create/update → `<resource.table>.list` |
| `delete_record` | edit | two-click confirm → delete → list |
| `back` | new, edit, list | go to resource list |
| `refresh` | any | reload current list or record |
| other | any | registry lookup; missing → `Unknown action: <name>` banner |

## Implementation plan

Integrator owns `Cargo.toml`, `Cargo.lock`, and all module stubs and locks. Cards below write disjoint files.

| Card | Owns (write) | Reads / depends on | Deliverable | Acceptance |
|---|---|---|---|---|
| UI-1 `ui-widgets` | `crates/railui-ui/src/**` | core screen/node types; this section | Theme, boot helpers, grid math, input helpers, buttons/banners, preview renderer | `cargo check -p railui-ui` exits 0; `cargo test -p railui-ui`: grid math (`1200 px`, `12x2` → width 600, height 64) and `x=1,w=8` → 50/400; unknown node preview does not panic |
| RT-1 `runtime-pure` | `crates/railui-runtime/src/{model.rs,watch.rs,actions.rs,store.rs}` | core + data contracts; this section | Pure conversion, delete arm, action registry, watcher, data error mapping, SQLite adapter | `cargo test -p railui-runtime model:: watch:: actions:: store::` passes: bad int/float, optional empty → null, bool false, defaults, two-click delete, missing action lookup, watcher add/change/remove/unchanged, error mapping |
| RT-2 `runtime-app` | `crates/railui-runtime/src/{lib.rs,app.rs}` | UI-1, RT-1, core, data | Working GPUI runtime with sidebar, list, forms, actions, reload, trace | `cargo check -p railui-runtime`; smoke launch stays alive 3 s with no panic; `RAILUI_TRACE=1` prints first-render line |
| QA-1 `runtime-smoke` | `crates/railui-runtime/tests/**`, `scripts/smoke-ui.sh` | RT-2, example project | Scripted launch and pure integration checks against the example DB | `cargo test -p railui-runtime --tests`; script returns 124 from timeout after 3 s and log contains `first render`; not proof of visuals |

RT-1 and RT-2 can run in parallel only after the integrator stages the runtime contract stubs (`model`, `watch`, `actions`, `store`, `Theme`/input helpers). Otherwise run RT-2 after RT-1. UI-1 and RT-1 can start in parallel if core/data type names are fixed.

## Acceptance checks

Commands and expected results (final versions run on the integrated tree):

1. `cargo check -p railui-ui -p railui-runtime` → exit 0.
2. `cargo test -p railui-ui -p railui-runtime` → all pass.
3. Pure model tests cover: optional empty text → null; bad integer/float → `WrongType`; boolean false stored; defaults on new form; delete first click false, second click true, reset false; missing action error message. Error mapping covers `Validation`, `Unique`, `NotFound`. Required/unique integration is checked against the real repository.
4. Watcher test: unchanged dir → `None`; add, edit, remove → `Some` with the right path; repeated poll → `None`.
5. Grid test: `grid_to_px(0,0,12,2,24.0,32.0,1200.0)` → `{0,0,600,64}`; `(1,0,8,2)` → `{50,0,400,64}`.
6. Smoke launch with the example project: `RAILUI_TRACE=1 timeout 3s ./target/debug/<app>` → exit 124, stderr has `railui: first render in`, no panic. A 3 s alive run proves startup, not visual correctness.
7. Manual visual checklist (human): sidebar and active resource; table rows and scroll; row click opens edit; save updates list; search narrows results; sort toggles; delete confirms twice; missing action banner; editing a screen file reloads it within 200 ms; broken JSON shows an error and keeps the old screen. None of these were visually checked in this research.
8. Perf instrumentation: release build with `RAILUI_TRACE=1`; first-render line under 300 ms on this host (measure; do not claim before measuring). Idle memory via `/proc/<pid>/status` or `smaps_rollup`; 100k-row scroll and search timings come from the data/QA cards.

**Research probe evidence (not a substitute for the integrated check):**

- Raw GPUI probe (`/tmp/gpui-probe`, target on home disk): 100,000-row `uniform_list`, row click listener, 250 ms timer loop, mouse drag handlers, absolute positioned node. `cargo check` exit 0; `cargo build` exit 0 (38 s); `timeout 3s .../gpui-probe` exit 124 under Wayland; 585 crates.
- Official `input.rs` copied to probe bin with font loader removed and `unicode-segmentation`, `log`, `anyhow` added: `cargo check --bin input` exit 0.
- `gpui-component` probe (`init`, `Root`, `Input`, `Button`): `cargo check` exit 0 (40 s), `cargo build` exit 0 (46 s), `timeout 3s .../gc-probe` exit 124 under Wayland; 676 crates. Helper bin with `new_input`, `new_textarea`, `Textarea`, `set_input_value`, and `on_input_change`: `cargo check --bin helpers` exit 0.

## Risks and open questions

- **GPUI is pre-1.0.** Pin `=0.3.0`; keep every GPUI import behind `railui-ui` re-exports. A GPUI bump is a dedicated change.
- **`gpui-component` is the biggest new dependency.** It adds 91 crates in the probe. It is version 1.0.0 and pins GPUI 0.3.0, but its `gpui-base` engine is large and its visual styling was not inspected. Fallback if it breaks: adapt `examples/input.rs` for single-line inputs (compiled) and write or drop multi-line editing; this is extra work, so decide early.
- **One unverified wrapper.** The input and textarea helpers compiled in the probe (`cargo check --bin helpers` exit 0). The generic `open_window` helper was not compiled as a standalone generic; UI-1 compile-checks it first.
- **Focus and clicks in forms are not manually tested.** Multiple inputs on one screen rely on `gpui-component` focus handling. The probe only launched a window; it did not type, tab, or click. Add a human check early in the runtime card.
- **Visual parity is unverified.** Runtime and studio share `Theme` and geometry, but layout inside node boxes (text wrap, table header height, input padding) needs visual review. Launch success is not visual proof.
- **Data seam.** Runtime uses the `02-data.md` types above. If data changes its names, adapt only in `store.rs`; keep SQL and rusqlite out of `app.rs`.
- **Core seam and sibling conflict.** `01` defines `ScreenDoc { …, nodes: Vec<Node> }` with `Node { id, rect, #[serde(flatten)] body: NodeBody }`; `04` assumes a `Node` enum that carries `id`/`rect` in each variant and names the screen type `Screen`. The integrator and core/studio owners must settle one shape before UI-1/RT-2. This section follows 01's `ScreenDoc`/`Node`/`NodeBody`. Runtime assumes `screens/<resource.table>.<kind>.json` and one table/search per screen.
- **Synchronous queries in render.** Page fills and search happen on the UI thread. Fine for local SQLite at 100k rows is an **estimate** until the data benchmark confirms under 50 ms. If it is slower, load pages in a pre-fetch task, not in render.
- **Hot reload scope.** Only screen files reload; schema changes need restart. A parse error keeps the last good screens, but a half-written save can trigger one failed poll before the next succeeds; the watcher must recover on the next poll.
- **X11 unverified.** Local machine lacks `libxkbcommon-x11`; Wayland only was launched. Keep `x11` feature on but record it as untested for 1.0.
- **Accessibility unverified.** `gpui-component` documents AccessKit support, but no screen-reader or keyboard-only pass was done. Do not claim accessibility conformance in 1.0.
- **Startup target.** The trace measures first render, not scanout; target under 300 ms must be measured on a release build and labeled with that limit.
