use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::Instant;

use railui_core::{
    Node, NodeBody, Resource, Schema, ScreenDoc, ScreenKind, humanize, load_all_screens,
};
use railui_data::{ListQuery, Page, Record, Sort, SortDir};
use railui_ui::gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FontWeight, IntoElement, Render, Subscription,
    Task, UniformListScrollHandle, Window, div, prelude::*, px, relative, rgb, uniform_list,
};
use railui_ui::{
    ButtonKind, InputState, TextareaState, Theme, button, error_banner, input_element, input_value,
    new_input, new_textarea, notice_banner, on_input_change, textarea_value,
};

use crate::actions::{
    ActionContext, ActionEntry, ActionOutcome, ActionRegistry, ActionTask, PendingAction,
};
use crate::model::{
    DeleteArm, FormValues, blank_form, display_record_value, form_to_record, record_is_trashed,
    record_to_form,
};
use crate::store::{RuntimeStore, map_data_error};
use crate::watch::{FailureAction, ReloadFlow, SchemaWatcher, ScreenWatcher, WATCH_POLL_INTERVAL};
use crate::{RunOptions, flag_enabled};

const PAGE_SIZE: usize = 200;
const ROW_HEIGHT: f32 = 32.0;
const TABLE_ROW_HEIGHT: f32 = 34.0;
const TRASHED_SAVE_ERROR: &str = "This record is in the trash; restore it before editing.";
const TRASHED_BANNER: &str = "This record is in the trash. Restore it before editing.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    List { resource: String },
    New { resource: String },
    Edit { resource: String, id: i64 },
}

impl Route {
    fn resource(&self) -> &str {
        match self {
            Route::List { resource } | Route::New { resource } | Route::Edit { resource, .. } => {
                resource
            }
        }
    }

    fn kind(&self) -> ScreenKind {
        match self {
            Route::List { .. } => ScreenKind::List,
            Route::New { .. } => ScreenKind::New,
            Route::Edit { .. } => ScreenKind::Edit,
        }
    }
}

struct ListState {
    query: String,
    sort: Option<Sort>,
    total: u64,
    pages: HashMap<usize, Vec<Record>>,
    scroll: UniformListScrollHandle,
    trashed: bool,
}

impl ListState {
    fn new() -> Self {
        Self {
            query: String::new(),
            sort: None,
            total: 0,
            pages: HashMap::new(),
            scroll: UniformListScrollHandle::new(),
            trashed: false,
        }
    }
}

enum FormControl {
    Input(Entity<InputState>),
    Textarea(Entity<TextareaState>),
}

struct FormState {
    resource: String,
    record_id: Option<i64>,
    controls: BTreeMap<String, FormControl>,
    bools: BTreeMap<String, bool>,
    field_errors: BTreeMap<String, String>,
    trashed: bool,
}

impl FormState {
    fn new(
        resource: &Resource,
        record_id: Option<i64>,
        values: FormValues,
        window: &mut Window,
        cx: &mut Context<RuntimeApp>,
    ) -> Self {
        let mut controls = BTreeMap::new();
        for field in &resource.fields {
            let value = values.text.get(&field.name).cloned().unwrap_or_default();
            let placeholder = match field.ty {
                railui_core::FieldType::DateTime => "YYYY-MM-DDTHH:MM:SSZ",
                railui_core::FieldType::Boolean => continue,
                _ => "",
            };
            match field.ty {
                railui_core::FieldType::Boolean => {}
                railui_core::FieldType::LongText => {
                    let state = new_textarea(window, cx, &value, placeholder);
                    controls.insert(field.name.clone(), FormControl::Textarea(state));
                }
                _ => {
                    let state = new_input(window, cx, &value, placeholder);
                    controls.insert(field.name.clone(), FormControl::Input(state));
                }
            }
        }
        Self {
            resource: resource.name.clone(),
            record_id,
            controls,
            bools: values.bools,
            field_errors: BTreeMap::new(),
            trashed: false,
        }
    }

    fn values(&self, resource: &Resource, cx: &App) -> FormValues {
        let mut text = BTreeMap::new();
        let mut bools = self.bools.clone();
        for field in &resource.fields {
            match field.ty {
                railui_core::FieldType::Boolean => {
                    bools.entry(field.name.clone()).or_insert(false);
                }
                railui_core::FieldType::LongText => {
                    if let Some(FormControl::Textarea(state)) = self.controls.get(&field.name) {
                        text.insert(field.name.clone(), textarea_value(state, cx));
                    }
                }
                _ => {
                    if let Some(FormControl::Input(state)) = self.controls.get(&field.name) {
                        text.insert(field.name.clone(), input_value(state, cx));
                    }
                }
            }
        }
        FormValues { text, bools }
    }
}

pub(crate) struct RuntimeApp {
    project_dir: PathBuf,
    app_name: String,
    schema: Schema,
    screens: BTreeMap<String, ScreenDoc>,
    store: RuntimeStore,
    actions: ActionRegistry,
    theme: Theme,
    route: Route,
    list: ListState,
    form: Option<FormState>,
    search_input: Option<Entity<InputState>>,
    search_sub: Option<Subscription>,
    error: Option<String>,
    reload_error: Option<String>,
    notice: Option<String>,
    schema_notice: Option<String>,
    delete_arm: DeleteArm,
    watcher: Option<ScreenWatcher>,
    schema_watcher: Option<SchemaWatcher>,
    watch_task: Option<Task<()>>,
    started: Instant,
    first_frame_logged: bool,
    trace: bool,
    pending_action: PendingAction,
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn list_title(title: &str, trashed: bool) -> String {
    if trashed {
        format!("{title} — Trash")
    } else {
        title.to_string()
    }
}

fn trash_toggle_label(trashed: bool) -> &'static str {
    if trashed { "Back to records" } else { "Trash" }
}

fn empty_table_message(trashed: bool) -> &'static str {
    if trashed {
        "Trash is empty"
    } else {
        "No records yet"
    }
}

fn delete_confirm_notice(trashed: bool) -> &'static str {
    if trashed {
        "Click delete again to delete permanently"
    } else {
        "Click delete again to confirm"
    }
}

/// Updates the reload error and notice without touching user-facing app errors.
/// Timed retries must not erase validation, save, or action feedback.
fn apply_reload_failure(
    reload_error: &mut Option<String>,
    notice: &mut Option<String>,
    error: String,
    action: FailureAction,
) -> bool {
    match action {
        FailureAction::Defer => false,
        FailureAction::Show => {
            *reload_error = Some(error);
            *notice = None;
            true
        }
        FailureAction::Keep => {
            if reload_error.as_deref() != Some(error.as_str()) {
                *reload_error = Some(error);
                true
            } else {
                false
            }
        }
    }
}

fn table_columns(resource: &Resource, screen: &ScreenDoc) -> Vec<railui_core::Field> {
    let explicit = screen.nodes.iter().find_map(|node| match &node.body {
        NodeBody::Table { columns } => Some(columns.clone()),
        _ => None,
    });
    let selected: Vec<railui_core::Field> = match explicit.flatten() {
        Some(columns) => columns
            .iter()
            .filter_map(|name| resource.field(name).cloned())
            .collect(),
        None => {
            let listed = resource.list_fields();
            let chosen: Vec<&railui_core::Field> = if listed.is_empty() {
                resource.fields.iter().collect()
            } else {
                listed
            };
            chosen.into_iter().cloned().collect()
        }
    };
    if selected.is_empty() {
        resource.fields.clone()
    } else {
        selected
    }
}

fn is_first_node_of_body(
    screen: &ScreenDoc,
    node_id: &str,
    predicate: fn(&NodeBody) -> bool,
) -> bool {
    screen
        .nodes
        .iter()
        .find(|node| predicate(&node.body))
        .map(|node| node.id == node_id)
        .unwrap_or(true)
}

impl RuntimeApp {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        project_dir: PathBuf,
        schema: Schema,
        screens: Vec<ScreenDoc>,
        store: RuntimeStore,
        actions: ActionRegistry,
        options: RunOptions,
        started: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let app_name = project_dir
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("railui")
            .to_string();
        let screens: BTreeMap<String, ScreenDoc> = screens
            .into_iter()
            .map(|screen| (screen.id.clone(), screen))
            .collect();
        let watcher = options
            .watch
            .then(|| ScreenWatcher::new(project_dir.join("screens")));
        let schema_watcher = options.watch.then(|| SchemaWatcher::new(&project_dir));
        let trace = flag_enabled("RAILUI_TRACE");
        let mut app = Self {
            project_dir,
            app_name,
            schema,
            screens,
            store,
            actions,
            theme: Theme::DARK,
            route: Route::List {
                resource: String::new(),
            },
            list: ListState::new(),
            form: None,
            search_input: None,
            search_sub: None,
            error: None,
            reload_error: None,
            notice: None,
            schema_notice: None,
            delete_arm: DeleteArm::new(),
            watcher,
            schema_watcher,
            watch_task: None,
            started,
            first_frame_logged: false,
            trace,
            pending_action: PendingAction::default(),
        };

        if let Some(screen_id) = options.start_screen {
            if !app.open_screen_id(&screen_id, window, cx) {
                app.open_first(window, cx);
            }
        } else {
            app.open_first(window, cx);
        }

        if app.watcher.is_some() {
            let task: Task<()> = cx.spawn_in(window, async move |this, cx| {
                let mut flow = ReloadFlow::new();
                loop {
                    cx.background_executor().timer(WATCH_POLL_INTERVAL).await;
                    let alive = this
                        .update_in(cx, |app: &mut RuntimeApp, window, cx| {
                            let schema_changed = app
                                .schema_watcher
                                .as_mut()
                                .map(|watcher| watcher.poll())
                                .unwrap_or(false);
                            if schema_changed {
                                app.schema_notice = Some(
                                    "schema.json changed. Restart the app to apply schema changes."
                                        .to_string(),
                                );
                                if app.trace {
                                    eprintln!(
                                        "railui: schema.json changed; restart to apply changes"
                                    );
                                }
                                cx.notify();
                            }

                            let now = Instant::now();
                            let changed = app
                                .watcher
                                .as_mut()
                                .map(|watcher| watcher.poll().is_some())
                                .unwrap_or(false);
                            let Some(attempt) = flow.should_attempt(changed, now) else {
                                return;
                            };
                            let reload_started = Instant::now();
                            match app.load_reload_screens() {
                                Ok(screens) => {
                                    let reload_ms = reload_started.elapsed().as_millis();
                                    flow.on_success();
                                    app.apply_reload_screens(screens, reload_ms, window, cx);
                                }
                                Err(error) => {
                                    let action = flow.on_failure(attempt);
                                    app.handle_reload_error(error, action, cx);
                                }
                            }
                            if app.trace {
                                eprintln!(
                                    "railui: screen reload attempt took {} ms ({} ms after launch)",
                                    reload_started.elapsed().as_millis(),
                                    app.started.elapsed().as_millis()
                                );
                            }
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
            });
            app.watch_task = Some(task);
        }
        app
    }

    fn current_screen(&self) -> Option<ScreenDoc> {
        let resource = self.schema.resource(self.route.resource())?;
        let id = ScreenDoc::screen_id(&resource.table, self.route.kind());
        self.screens.get(&id).cloned()
    }

    fn current_resource(&self) -> Option<Resource> {
        self.schema.resource(self.route.resource()).cloned()
    }

    fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(first) = self.schema.resources.first().map(|r| r.name.clone()) {
            self.open_list(&first, window, cx);
        } else {
            self.route = Route::List {
                resource: String::new(),
            };
            self.form = None;
            self.search_input = None;
            self.search_sub = None;
            self.list = ListState::new();
            self.error = None;
            self.notice = None;
            self.pending_action.cancel();
            cx.notify();
        }
    }

    fn open_screen_id(
        &mut self,
        screen_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(screen) = self.screens.get(screen_id).cloned() else {
            return false;
        };
        let Some(resource) = self.schema.resource(&screen.resource).cloned() else {
            return false;
        };
        match screen.kind {
            ScreenKind::List => {
                self.open_list(&resource.name, window, cx);
                true
            }
            ScreenKind::New => {
                self.open_new(&resource.name, window, cx);
                true
            }
            ScreenKind::Edit => {
                let query = ListQuery {
                    search: None,
                    sort: None,
                    page: Page::new(0, 1),
                };
                let first_id = match self.store.list(&resource.name, &query) {
                    Ok(result) => result
                        .rows
                        .first()
                        .and_then(|row| row.get("id"))
                        .and_then(|value| value.as_i64()),
                    Err(err) => {
                        self.error = Some(map_data_error(err).message);
                        None
                    }
                };
                if let Some(id) = first_id {
                    self.open_edit(&resource.name, id, window, cx);
                } else {
                    self.open_list(&resource.name, window, cx);
                }
                true
            }
        }
    }

    fn sync_list_search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(resource) = self.current_resource() else {
            return;
        };
        let list_id = format!("{}.list", resource.table);
        let placeholder = self.screens.get(&list_id).and_then(|screen| {
            screen.nodes.iter().find_map(|node| match &node.body {
                NodeBody::Search { placeholder } => {
                    Some(placeholder.clone().unwrap_or_else(|| "Search".to_string()))
                }
                _ => None,
            })
        });
        match placeholder {
            Some(placeholder) if self.search_input.is_none() => {
                let input = new_input(window, cx, &self.list.query, &placeholder);
                let input_for_sub = input.clone();
                let sub = on_input_change(cx, &input, move |this: &mut RuntimeApp, cx| {
                    this.list.query = input_value(&input_for_sub, cx);
                    this.refresh_list_page_zero(cx);
                });
                self.search_input = Some(input);
                self.search_sub = Some(sub);
            }
            None => {
                self.search_input = None;
                self.search_sub = None;
            }
            _ => {}
        }
    }

    fn open_list(&mut self, resource_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_list_scoped(resource_name, false, window, cx);
    }

    fn open_list_scoped(
        &mut self,
        resource_name: &str,
        trashed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(resource) = self.schema.resource(resource_name).cloned() else {
            self.error = Some(format!("Unknown resource `{resource_name}`"));
            self.notice = None;
            cx.notify();
            return;
        };
        let screen_id = format!("{}.list", resource.table);
        let has_screen = self.screens.contains_key(&screen_id);

        self.route = Route::List {
            resource: resource.name.clone(),
        };
        self.form = None;
        self.delete_arm.reset();
        self.search_input = None;
        self.search_sub = None;
        self.list = ListState::new();
        self.list.trashed = trashed && resource.soft_delete;
        self.error = None;
        self.notice = None;
        self.pending_action.cancel();

        if has_screen {
            self.sync_list_search_input(window, cx);
            self.refresh_list_page_zero(cx);
        } else {
            self.error = Some(format!("Missing screen `{screen_id}`"));
        }
        cx.notify();
    }

    fn open_new(&mut self, resource_name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(resource) = self.schema.resource(resource_name).cloned() else {
            self.error = Some(format!("Unknown resource `{resource_name}`"));
            self.notice = None;
            cx.notify();
            return;
        };
        let screen_id = format!("{}.new", resource.table);
        if !self.screens.contains_key(&screen_id) {
            self.error = Some(format!("Missing screen `{screen_id}`"));
            self.notice = None;
            cx.notify();
            return;
        }
        let values = blank_form(&resource);
        self.form = Some(FormState::new(&resource, None, values, window, cx));
        self.route = Route::New {
            resource: resource.name.clone(),
        };
        self.search_input = None;
        self.search_sub = None;
        self.delete_arm.reset();
        self.error = None;
        self.notice = None;
        self.pending_action.cancel();
        cx.notify();
    }

    fn open_edit(
        &mut self,
        resource_name: &str,
        id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(resource) = self.schema.resource(resource_name).cloned() else {
            self.error = Some(format!("Unknown resource `{resource_name}`"));
            self.notice = None;
            cx.notify();
            return;
        };
        let screen_id = format!("{}.edit", resource.table);
        if !self.screens.contains_key(&screen_id) {
            self.error = Some(format!("Missing screen `{screen_id}`"));
            self.notice = None;
            cx.notify();
            return;
        }
        let record = match self.store.get_any(&resource.name, id) {
            Ok(Some(record)) => record,
            Ok(None) => {
                self.error = Some(format!("{} #{id} was not found", resource.name));
                self.notice = None;
                cx.notify();
                return;
            }
            Err(err) => {
                self.error = Some(map_data_error(err).message);
                self.notice = None;
                cx.notify();
                return;
            }
        };
        let trashed = record_is_trashed(&record);
        let values = record_to_form(&resource, &record);
        let mut form = FormState::new(&resource, Some(id), values, window, cx);
        form.trashed = trashed;
        self.form = Some(form);
        self.route = Route::Edit {
            resource: resource.name.clone(),
            id,
        };
        self.search_input = None;
        self.search_sub = None;
        self.delete_arm.reset();
        self.error = None;
        self.notice = None;
        self.pending_action.cancel();
        cx.notify();
    }

    fn refresh_list_page_zero(&mut self, cx: &mut Context<Self>) {
        let resource_name = self.route.resource().to_string();
        let Some(resource) = self.schema.resource(&resource_name) else {
            return;
        };
        let list_id = format!("{}.list", resource.table);
        if !self.screens.contains_key(&list_id) {
            return;
        }
        let query = ListQuery {
            search: non_empty(&self.list.query),
            sort: self.list.sort.clone(),
            page: Page::new(0, PAGE_SIZE as u32),
        };
        let result = if self.list.trashed && resource.soft_delete {
            self.store.list_trashed(&resource_name, &query)
        } else {
            self.store.list(&resource_name, &query)
        };
        match result {
            Ok(result) => {
                self.list.total = result.total;
                self.list.pages.clear();
                self.list.pages.insert(0, result.rows);
                self.list.scroll = UniformListScrollHandle::new();
                self.error = None;
            }
            Err(err) => {
                self.error = Some(map_data_error(err).message);
                self.notice = None;
            }
        }
        cx.notify();
    }

    fn ensure_page(&mut self, page: usize) {
        if self.list.pages.contains_key(&page) {
            return;
        }
        let resource_name = self.route.resource().to_string();
        let Some(resource) = self.schema.resource(&resource_name) else {
            return;
        };
        let list_id = format!("{}.list", resource.table);
        if !self.screens.contains_key(&list_id) {
            return;
        }
        let query = ListQuery {
            search: non_empty(&self.list.query),
            sort: self.list.sort.clone(),
            page: Page::new((page * PAGE_SIZE) as u32, PAGE_SIZE as u32),
        };
        let result = if self.list.trashed && resource.soft_delete {
            self.store.list_trashed(&resource_name, &query)
        } else {
            self.store.list(&resource_name, &query)
        };
        match result {
            Ok(result) => {
                self.list.pages.insert(page, result.rows);
            }
            Err(err) => {
                self.list.pages.insert(page, Vec::new());
                self.error = Some(map_data_error(err).message);
                self.notice = None;
            }
        }
    }

    fn toggle_sort(&mut self, field: &str, cx: &mut Context<Self>) {
        let next_dir = match &self.list.sort {
            Some(current) if current.field == field => match current.dir {
                SortDir::Asc => SortDir::Desc,
                SortDir::Desc => SortDir::Asc,
            },
            _ => SortDir::Asc,
        };
        self.list.sort = Some(Sort {
            field: field.to_string(),
            dir: next_dir,
        });
        self.refresh_list_page_zero(cx);
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref() else {
            return;
        };
        if form.trashed {
            self.error = Some(TRASHED_SAVE_ERROR.to_string());
            self.notice = None;
            cx.notify();
            return;
        }
        let resource_name = form.resource.clone();
        let Some(resource) = self.schema.resource(&resource_name).cloned() else {
            return;
        };
        let values = form.values(&resource, cx);
        let record_id = form.record_id;
        let record = match form_to_record(&resource, &values) {
            Ok(record) => record,
            Err(errors) => {
                if let Some(form) = self.form.as_mut() {
                    form.field_errors = errors
                        .into_iter()
                        .map(|error| (error.field, error.message))
                        .collect();
                }
                self.error = Some("Please fix the highlighted fields.".to_string());
                self.notice = None;
                cx.notify();
                return;
            }
        };
        let result = match record_id {
            Some(id) => self.store.update(&resource_name, id, &record),
            None => self.store.insert(&resource_name, &record),
        };
        match result {
            Ok(_) => {
                self.open_list(&resource_name, window, cx);
                self.notice = Some("Saved".to_string());
                self.error = None;
                cx.notify();
            }
            Err(err) => {
                let record_in_trash = matches!(&err, railui_data::DataError::RecordInTrash { .. });
                let ui = map_data_error(err);
                if let Some(form) = self.form.as_mut() {
                    form.field_errors = ui.fields;
                    if record_in_trash {
                        form.trashed = true;
                    }
                }
                self.error = Some(ui.message);
                self.notice = None;
                cx.notify();
            }
        }
    }

    fn delete_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref() else {
            self.error = Some("Delete is only available on an edit screen".to_string());
            self.notice = None;
            cx.notify();
            return;
        };
        let Some(record_id) = form.record_id else {
            self.error = Some("Delete is only available on an edit screen".to_string());
            self.notice = None;
            cx.notify();
            return;
        };
        let resource_name = form.resource.clone();
        let trashed = form.trashed;
        let soft_delete = self
            .schema
            .resource(&resource_name)
            .is_some_and(|resource| resource.soft_delete);
        if !self.delete_arm.confirm(record_id) {
            self.notice = Some(delete_confirm_notice(trashed).to_string());
            self.error = None;
            cx.notify();
            return;
        }
        if trashed {
            match self.store.purge(&resource_name, record_id) {
                Ok(deleted) => {
                    self.open_list_scoped(&resource_name, true, window, cx);
                    self.notice = Some(if deleted {
                        "Permanently deleted".to_string()
                    } else {
                        "Record was already deleted".to_string()
                    });
                    self.error = None;
                    cx.notify();
                }
                Err(err) => {
                    self.error = Some(map_data_error(err).message);
                    self.notice = None;
                    cx.notify();
                }
            }
            return;
        }
        match self.store.delete(&resource_name, record_id) {
            Ok(deleted) => {
                self.open_list(&resource_name, window, cx);
                self.notice = Some(if deleted {
                    if soft_delete {
                        "Moved to trash".to_string()
                    } else {
                        "Deleted".to_string()
                    }
                } else {
                    "Record was already deleted".to_string()
                });
                self.error = None;
                cx.notify();
            }
            Err(err) => {
                self.error = Some(map_data_error(err).message);
                self.notice = None;
                cx.notify();
            }
        }
    }

    fn restore_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref() else {
            self.error = Some("Restore is only available on an edit screen".to_string());
            self.notice = None;
            cx.notify();
            return;
        };
        let Some(record_id) = form.record_id else {
            self.error = Some("Restore is only available on an edit screen".to_string());
            self.notice = None;
            cx.notify();
            return;
        };
        let resource_name = form.resource.clone();
        match self.store.restore(&resource_name, record_id) {
            Ok(restored) => {
                self.open_list(&resource_name, window, cx);
                self.notice = Some(if restored {
                    "Restored".to_string()
                } else {
                    "Record was not in the trash".to_string()
                });
                self.error = None;
                cx.notify();
            }
            Err(err) => {
                let ui = map_data_error(err);
                if let Some(form) = self.form.as_mut() {
                    form.field_errors = ui.fields;
                }
                self.error = Some(ui.message);
                self.notice = None;
                cx.notify();
            }
        }
    }

    fn toggle_trash(&mut self, cx: &mut Context<Self>) {
        let Some(resource) = self.current_resource() else {
            return;
        };
        if !resource.soft_delete {
            return;
        }
        self.list.trashed = !self.list.trashed;
        self.list.total = 0;
        self.list.pages.clear();
        self.list.scroll = UniformListScrollHandle::new();
        self.delete_arm.reset();
        self.error = None;
        self.notice = None;
        self.refresh_list_page_zero(cx);
    }

    fn finish_custom_action(
        &mut self,
        result: Result<ActionOutcome, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(ActionOutcome::Stay) => {
                self.notice = None;
                cx.notify();
            }
            Ok(ActionOutcome::Refresh) => self.on_action("refresh", window, cx),
            Ok(ActionOutcome::OpenScreen(screen_id)) => {
                if !self.open_screen_id(&screen_id, window, cx) {
                    self.error = Some(format!("Unknown screen `{screen_id}`"));
                    self.notice = None;
                    cx.notify();
                }
            }
            Ok(ActionOutcome::Message(message)) => {
                self.notice = Some(message);
                self.error = None;
                cx.notify();
            }
            Err(message) => {
                self.error = Some(message);
                self.notice = None;
                cx.notify();
            }
        }
    }

    fn run_custom_action(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (resource_name, record_id) = match &self.route {
            Route::List { resource } | Route::New { resource } => (Some(resource.clone()), None),
            Route::Edit { resource, id } => (Some(resource.clone()), Some(*id)),
        };
        match self.actions.resolve(name) {
            Some(ActionEntry::Sync(handler)) => {
                let result = {
                    let context = ActionContext {
                        project_dir: &self.project_dir,
                        schema: &self.schema,
                        resource_name: resource_name.as_deref(),
                        record_id,
                    };
                    handler(&context)
                };
                self.finish_custom_action(result, window, cx);
            }
            Some(ActionEntry::Async(handler)) => {
                let serial = self.pending_action.begin();
                let task = ActionTask {
                    project_dir: self.project_dir.clone(),
                    schema: self.schema.clone(),
                    resource_name,
                    record_id,
                };
                self.error = None;
                self.notice = Some(format!("Running {name}..."));
                cx.notify();
                cx.spawn_in(window, async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { handler(task).await })
                        .await;
                    this.update_in(cx, |app: &mut RuntimeApp, window, cx| {
                        if !app.pending_action.accept(serial) {
                            return;
                        }
                        app.finish_custom_action(result, window, cx);
                    })
                    .ok();
                })
                .detach();
            }
            None => {
                self.error = Some(format!("Unknown action: {name}"));
                self.notice = None;
                cx.notify();
            }
        }
    }

    fn on_action(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_action.cancel();
        if action != "delete_record" {
            self.delete_arm.reset();
            self.error = None;
            self.notice = None;
        }
        match action {
            "new_record" => {
                let resource = self.route.resource().to_string();
                self.open_new(&resource, window, cx);
            }
            "save_record" => self.save_form(window, cx),
            "delete_record" => self.delete_current(window, cx),
            "restore_record" => self.restore_current(window, cx),
            "toggle_trash" => self.toggle_trash(cx),
            "back" => {
                let resource = self.route.resource().to_string();
                let trashed_form = matches!(self.route, Route::Edit { .. })
                    && self.form.as_ref().is_some_and(|form| form.trashed);
                if trashed_form {
                    self.open_list_scoped(&resource, true, window, cx);
                } else {
                    self.open_list(&resource, window, cx);
                }
            }
            "refresh" => match self.route.clone() {
                Route::List { .. } => self.refresh_list_page_zero(cx),
                Route::New { resource } => self.open_new(&resource, window, cx),
                Route::Edit { resource, id } => self.open_edit(&resource, id, window, cx),
            },
            other => self.run_custom_action(other, window, cx),
        }
    }

    fn load_reload_screens(&self) -> Result<Vec<ScreenDoc>, String> {
        load_all_screens(&self.project_dir, &self.schema).map_err(|errors| {
            errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    fn apply_reload_screens(
        &mut self,
        screens: Vec<ScreenDoc>,
        reload_ms: u128,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.screens = screens
            .into_iter()
            .map(|screen| (screen.id.clone(), screen))
            .collect();
        if self.current_screen().is_none() {
            if let Some(first) = self.schema.resources.first().map(|r| r.name.clone()) {
                self.open_list(&first, window, cx);
            } else {
                self.route = Route::List {
                    resource: String::new(),
                };
                self.form = None;
                self.search_input = None;
                self.search_sub = None;
            }
        } else if matches!(self.route, Route::List { .. }) {
            self.sync_list_search_input(window, cx);
        }
        self.pending_action.cancel();
        self.reload_error = None;
        self.notice = Some(reload_notice(reload_ms));
        self.error = None;
        cx.notify();
    }

    fn handle_reload_error(
        &mut self,
        error: String,
        action: FailureAction,
        cx: &mut Context<Self>,
    ) {
        if apply_reload_failure(&mut self.reload_error, &mut self.notice, error, action) {
            cx.notify();
        }
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let active = self.route.resource().to_string();
        let mut sidebar = div()
            .id("sidebar")
            .w(px(220.))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(theme.panel))
            .border_r_1()
            .border_color(rgb(theme.border))
            .p_3()
            .gap_2()
            .child(div().text_xs().text_color(rgb(theme.muted)).child("RAILUI"))
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme.text))
                    .child(self.app_name.clone()),
            )
            .child(div().h(px(1.)).bg(rgb(theme.border)));

        if self.schema.resources.is_empty() {
            sidebar = sidebar.child(
                div()
                    .text_sm()
                    .text_color(rgb(theme.muted))
                    .child("No resources yet"),
            );
        }
        for resource in &self.schema.resources {
            let resource_name = resource.name.clone();
            let label = humanize(&resource.table);
            let is_active = resource_name == active;
            let item = div()
                .id(format!("nav-{}", resource_name))
                .px_3()
                .py_2()
                .rounded_md()
                .cursor_pointer()
                .text_sm()
                .when(is_active, |el| {
                    el.bg(rgb(theme.surface))
                        .text_color(rgb(theme.accent))
                        .font_weight(FontWeight::BOLD)
                })
                .when(!is_active, |el| {
                    el.text_color(rgb(theme.muted)).hover(move |style| {
                        style.bg(rgb(theme.surface)).text_color(rgb(theme.text))
                    })
                })
                .on_click(
                    cx.listener(move |this: &mut RuntimeApp, _: &ClickEvent, window, cx| {
                        this.open_list(&resource_name, window, cx);
                    }),
                )
                .child(label);
            sidebar = sidebar.child(item);
        }
        sidebar.into_any_element()
    }

    fn render_screen(
        &mut self,
        screen: &ScreenDoc,
        resource: &Resource,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let height = railui_ui::page_height(screen.max_row() as f32, ROW_HEIGHT);
        let mut page = div().relative().w_full().h(px(height));

        for node in &screen.nodes {
            let rect = node.rect;
            let content = self.render_node(node, screen, resource, cx);
            let boxed = div()
                .absolute()
                .left(relative(rect.x as f32 / 24.0))
                .top(px(rect.y as f32 * ROW_HEIGHT))
                .w(relative(rect.w as f32 / 24.0))
                .h(px(rect.h as f32 * ROW_HEIGHT))
                .overflow_hidden()
                .child(content);
            page = page.child(boxed);
        }
        page.into_any_element()
    }

    fn render_node(
        &mut self,
        node: &Node,
        screen: &ScreenDoc,
        resource: &Resource,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        match &node.body {
            NodeBody::Heading { text } => div()
                .size_full()
                .flex()
                .items_center()
                .px_1()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(theme.text))
                        .text_ellipsis()
                        .child(text.clone()),
                )
                .into_any_element(),
            NodeBody::Text { text } => div()
                .size_full()
                .px_1()
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme.muted))
                        .child(text.clone()),
                )
                .into_any_element(),
            NodeBody::Divider => div()
                .size_full()
                .flex()
                .items_center()
                .child(div().w_full().h(px(1.)).bg(rgb(theme.border)))
                .into_any_element(),
            NodeBody::Field { field, label } => {
                self.render_field_node(node, screen, resource, field, label.as_deref(), cx)
            }
            NodeBody::Button { label, action } => {
                let kind = match action.as_str() {
                    "save_record" | "new_record" => ButtonKind::Primary,
                    "delete_record" => ButtonKind::Danger,
                    "back" => ButtonKind::Secondary,
                    "refresh" => ButtonKind::Ghost,
                    _ => ButtonKind::Secondary,
                };
                let id = format!("btn-{}-{}", screen.id, node.id);
                let action = action.clone();
                let element = button(
                    id,
                    label.clone(),
                    kind,
                    theme,
                    cx.listener(move |this: &mut RuntimeApp, _: &ClickEvent, window, cx| {
                        this.on_action(&action, window, cx);
                    }),
                );
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .child(element)
                    .into_any_element()
            }
            NodeBody::Search { placeholder } => {
                if !is_first_node_of_body(screen, &node.id, |body| {
                    matches!(body, NodeBody::Search { .. })
                }) {
                    return muted_box("Only one search box per screen", theme);
                }
                if let Some(input) = &self.search_input {
                    div()
                        .size_full()
                        .w_full()
                        .child(input_element(input))
                        .into_any_element()
                } else {
                    let message = placeholder.clone().unwrap_or_else(|| "Search".to_string());
                    muted_box(&message, theme)
                }
            }
            NodeBody::Table { .. } => {
                if !is_first_node_of_body(screen, &node.id, |body| {
                    matches!(body, NodeBody::Table { .. })
                }) {
                    return muted_box("Only one table per screen", theme);
                }
                self.render_table_node(node, screen, resource, cx)
            }
        }
    }

    fn render_field_node(
        &self,
        node: &Node,
        screen: &ScreenDoc,
        resource: &Resource,
        field_name: &str,
        label_override: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let Some(field) = resource.field(field_name) else {
            return muted_box(&format!("Unknown field `{field_name}`"), theme);
        };
        let label = label_override
            .filter(|label| !label.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| field.display_label());
        let error = self
            .form
            .as_ref()
            .and_then(|form| form.field_errors.get(field_name).cloned());
        let label_color = if error.is_some() {
            theme.danger
        } else {
            theme.muted
        };
        let label_text = match error.clone() {
            Some(message) => {
                // Field boxes are short on the grid; show the error in the label
                // row so it stays visible instead of being clipped below the input.
                if message
                    .to_ascii_lowercase()
                    .starts_with(&label.to_ascii_lowercase())
                {
                    message
                } else {
                    format!("{label} — {message}")
                }
            }
            None => label,
        };
        let mut wrapper = div().size_full().flex().flex_col().gap_1().px_1().child(
            div()
                .w_full()
                .min_w(px(0.))
                .text_xs()
                .text_color(rgb(label_color))
                .text_ellipsis()
                .child(label_text),
        );

        match field.ty {
            railui_core::FieldType::Boolean => {
                let checked = self
                    .form
                    .as_ref()
                    .and_then(|form| form.bools.get(field_name))
                    .copied()
                    .unwrap_or(false);
                let fname = field_name.to_string();
                let check = div()
                    .id(format!("check-{}-{}", screen.id, node.id))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_click(cx.listener(
                        move |this: &mut RuntimeApp, _: &ClickEvent, _window, cx| {
                            if let Some(form) = this.form.as_mut() {
                                let entry = form.bools.entry(fname.clone()).or_insert(false);
                                *entry = !*entry;
                            }
                            cx.notify();
                        },
                    ))
                    .child(
                        div()
                            .w(px(18.))
                            .h(px(18.))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(if checked { theme.accent } else { theme.border }))
                            .bg(rgb(if checked { theme.accent } else { theme.surface }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .text_color(rgb(theme.accent_text))
                            .when(checked, |el| el.child("✓")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(theme.text))
                            .child(if checked { "Yes" } else { "No" }),
                    );
                wrapper = wrapper.child(check);
            }
            railui_core::FieldType::LongText => {
                if let Some(FormControl::Textarea(state)) = self
                    .form
                    .as_ref()
                    .and_then(|form| form.controls.get(field_name))
                {
                    wrapper = wrapper.child(
                        div()
                            .w_full()
                            .flex_grow(1.0)
                            .min_h(px(0.))
                            .child(railui_ui::Textarea::new(state).h_full().into_any_element()),
                    );
                }
            }
            _ => {
                if let Some(FormControl::Input(state)) = self
                    .form
                    .as_ref()
                    .and_then(|form| form.controls.get(field_name))
                {
                    wrapper = wrapper.child(div().w_full().child(input_element(state)));
                }
            }
        }

        wrapper.into_any_element()
    }

    fn render_table_node(
        &mut self,
        node: &Node,
        screen: &ScreenDoc,
        resource: &Resource,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let columns = table_columns(resource, screen);
        let resource_name = resource.name.clone();
        let screen_id = screen.id.clone();

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(32.))
            .flex_shrink_0()
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(rgb(theme.border))
            .bg(rgb(theme.surface));
        for field in &columns {
            let arrow = match &self.list.sort {
                Some(sort) if sort.field == field.name => match sort.dir {
                    SortDir::Asc => " ^",
                    SortDir::Desc => " v",
                },
                _ => "",
            };
            let label = format!("{}{}", field.display_label(), arrow);
            let field_name = field.name.clone();
            header = header.child(
                div()
                    .id(format!("hdr-{}-{}-{}", screen_id, node.id, field.name))
                    .flex_1()
                    .min_w(px(0.))
                    .px_1()
                    .cursor_pointer()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(theme.muted))
                    .hover(move |style| style.text_color(rgb(theme.text)))
                    .on_click(cx.listener(
                        move |this: &mut RuntimeApp, _: &ClickEvent, _window, cx| {
                            this.toggle_sort(&field_name, cx);
                        },
                    ))
                    .child(label),
            );
        }

        let total = usize::try_from(self.list.total).unwrap_or(usize::MAX);
        let body: AnyElement = if total == 0 {
            div()
                .flex_grow(1.0)
                .min_h(px(0.))
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(rgb(theme.muted))
                .child(empty_table_message(self.list.trashed))
                .into_any_element()
        } else {
            let columns_for_rows = columns.clone();
            let resource_for_rows = resource_name.clone();
            let scroll = self.list.scroll.clone();
            uniform_list(
                "rows",
                total,
                cx.processor(
                    move |this: &mut RuntimeApp,
                          range: std::ops::Range<usize>,
                          _window,
                          cx: &mut Context<RuntimeApp>| {
                        let mut items = Vec::with_capacity(range.len());
                        for index in range {
                            let page = index / PAGE_SIZE;
                            if !this.list.pages.contains_key(&page) {
                                this.ensure_page(page);
                            }
                            let record = this
                                .list
                                .pages
                                .get(&page)
                                .and_then(|rows| rows.get(index % PAGE_SIZE))
                                .cloned();
                            let element = match record {
                                Some(record) => {
                                    let record_id =
                                        record.get("id").and_then(|value| value.as_i64());
                                    let resource_for_click = resource_for_rows.clone();
                                    let columns_for_row = columns_for_rows.clone();
                                    let mut row = div()
                                        .id(("row", index))
                                        .h(px(TABLE_ROW_HEIGHT))
                                        .w_full()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .px_3()
                                        .gap_2()
                                        .border_b_1()
                                        .border_color(rgb(theme.border))
                                        .cursor_pointer()
                                        .hover(move |style| style.bg(rgb(theme.surface)));
                                    for field in &columns_for_row {
                                        row = row.child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.))
                                                .text_ellipsis()
                                                .text_sm()
                                                .text_color(rgb(theme.text))
                                                .child(display_record_value(field, &record)),
                                        );
                                    }
                                    row.on_click(cx.listener(
                                        move |this: &mut RuntimeApp, _: &ClickEvent, window, cx| {
                                            if let Some(id) = record_id {
                                                this.open_edit(&resource_for_click, id, window, cx);
                                            }
                                        },
                                    ))
                                    .into_any_element()
                                }
                                None => div()
                                    .h(px(TABLE_ROW_HEIGHT))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .text_sm()
                                    .text_color(rgb(theme.muted))
                                    .child("Loading...")
                                    .into_any_element(),
                            };
                            items.push(element);
                        }
                        items
                    },
                ),
            )
            .track_scroll(&scroll)
            .flex_grow(1.0)
            .min_h(px(0.))
            .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .rounded_md()
            .border_1()
            .border_color(rgb(theme.border))
            .bg(rgb(theme.bg))
            .overflow_hidden()
            .child(header)
            .child(body)
            .into_any_element()
    }
}

fn reload_notice(reload_ms: u128) -> String {
    format!("Screens reloaded in {reload_ms} ms")
}

fn muted_box(message: &str, theme: Theme) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .px_2()
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.border))
        .bg(rgb(theme.surface))
        .text_sm()
        .text_color(rgb(theme.muted))
        .child(message.to_string())
        .into_any_element()
}

impl Render for RuntimeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.trace && !self.first_frame_logged {
            eprintln!(
                "railui: first render in {} ms",
                self.started.elapsed().as_millis()
            );
            self.first_frame_logged = true;
        }

        let theme = self.theme;
        let sidebar = self.render_sidebar(cx);
        let screen = self.current_screen();
        let resource = self.current_resource();
        let title = screen
            .as_ref()
            .map(|screen| screen.title.clone())
            .or_else(|| resource.as_ref().map(|resource| humanize(&resource.table)))
            .unwrap_or_else(|| "railui".to_string());
        let title = list_title(
            &title,
            matches!(self.route, Route::List { .. }) && self.list.trashed,
        );
        let show_trash_toggle = matches!(self.route, Route::List { .. })
            && screen.is_some()
            && resource
                .as_ref()
                .is_some_and(|resource| resource.soft_delete);
        let trash_label = trash_toggle_label(self.list.trashed);
        let mut header = div()
            .h(px(56.))
            .flex_shrink_0()
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(rgb(theme.border))
            .child(div().text_xl().font_weight(FontWeight::BOLD).child(title));
        if show_trash_toggle {
            header = header.child(button(
                "toggle-trash",
                trash_label.to_string(),
                ButtonKind::Secondary,
                theme,
                cx.listener(|this: &mut RuntimeApp, _: &ClickEvent, _window, cx| {
                    this.toggle_trash(cx);
                }),
            ));
        }

        let mut content = div()
            .flex()
            .flex_col()
            .flex_grow(1.0)
            .min_w(px(0.))
            .h_full()
            .bg(rgb(theme.bg))
            .text_color(rgb(theme.text))
            .child(header);

        if let Some(error) = self.error.clone().or_else(|| self.reload_error.clone()) {
            content = content.child(
                div()
                    .px_4()
                    .pt_3()
                    .flex_shrink_0()
                    .child(error_banner(error, theme)),
            );
        }
        if let Some(notice) = self.notice.clone() {
            content = content.child(
                div()
                    .px_4()
                    .pt_3()
                    .flex_shrink_0()
                    .child(notice_banner(notice, theme)),
            );
        }
        if let Some(notice) = self.schema_notice.clone() {
            content = content.child(
                div()
                    .px_4()
                    .pt_3()
                    .flex_shrink_0()
                    .child(notice_banner(notice, theme)),
            );
        }
        if self.form.as_ref().is_some_and(|form| form.trashed) {
            content = content.child(
                div()
                    .px_4()
                    .pt_3()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_grow(1.0)
                            .child(notice_banner(TRASHED_BANNER.to_string(), theme)),
                    )
                    .child(button(
                        "restore-record",
                        "Restore".to_string(),
                        ButtonKind::Primary,
                        theme,
                        cx.listener(|this: &mut RuntimeApp, _: &ClickEvent, window, cx| {
                            this.on_action("restore_record", window, cx);
                        }),
                    )),
            );
        }

        let body: AnyElement = match (screen.as_ref(), resource.as_ref()) {
            (Some(screen), Some(resource)) => self.render_screen(screen, resource, window, cx),
            _ => {
                let message = if self.schema.resources.is_empty() {
                    "No resources yet. Add one with `railui generate resource`, then restart."
                } else {
                    "This screen is missing. Pick a resource on the left."
                };
                div()
                    .p_8()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(theme.text))
                            .child("Welcome to railui"),
                    )
                    .child(div().text_sm().text_color(rgb(theme.muted)).child(message))
                    .into_any_element()
            }
        };

        content = content.child(
            div()
                .id("page-scroll")
                .flex_grow(1.0)
                .min_h(px(0.))
                .w_full()
                .overflow_y_scroll()
                .child(div().w_full().px_4().py_4().child(body)),
        );

        div()
            .size_full()
            .flex()
            .flex_row()
            .bg(rgb(theme.bg))
            .text_color(rgb(theme.text))
            .child(sidebar)
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_failure_actions_preserve_user_feedback() {
        let mut reload_error: Option<String> = None;
        let mut notice = Some("Saved".to_string());

        // A deferred failure leaves an existing notice alone.
        assert!(!apply_reload_failure(
            &mut reload_error,
            &mut notice,
            "bad json".to_string(),
            FailureAction::Defer
        ));
        assert_eq!(reload_error, None);
        assert_eq!(notice.as_deref(), Some("Saved"));

        // Showing the settled error clears an old notice.
        assert!(apply_reload_failure(
            &mut reload_error,
            &mut notice,
            "bad json".to_string(),
            FailureAction::Show
        ));
        assert_eq!(reload_error.as_deref(), Some("bad json"));
        assert_eq!(notice, None);

        // A user notice set after the banner shows stays when a retry fails.
        notice = Some("Saved".to_string());
        assert!(!apply_reload_failure(
            &mut reload_error,
            &mut notice,
            "bad json".to_string(),
            FailureAction::Keep
        ));
        assert_eq!(reload_error.as_deref(), Some("bad json"));
        assert_eq!(notice.as_deref(), Some("Saved"));

        // Changed reload error text updates only the reload error.
        assert!(apply_reload_failure(
            &mut reload_error,
            &mut notice,
            "different json error".to_string(),
            FailureAction::Keep
        ));
        assert_eq!(reload_error.as_deref(), Some("different json error"));
        assert_eq!(notice.as_deref(), Some("Saved"));
    }

    #[test]
    fn reload_notice_reports_elapsed_milliseconds() {
        assert_eq!(reload_notice(0), "Screens reloaded in 0 ms");
        assert_eq!(reload_notice(17), "Screens reloaded in 17 ms");
    }

    #[test]
    fn trash_chrome_labels_follow_the_active_or_trash_scope() {
        assert_eq!(list_title("Posts", false), "Posts");
        assert_eq!(list_title("Posts", true), "Posts — Trash");
        assert_eq!(trash_toggle_label(false), "Trash");
        assert_eq!(trash_toggle_label(true), "Back to records");
        assert_eq!(empty_table_message(false), "No records yet");
        assert_eq!(empty_table_message(true), "Trash is empty");
        assert_eq!(
            delete_confirm_notice(false),
            "Click delete again to confirm"
        );
        assert_eq!(
            delete_confirm_notice(true),
            "Click delete again to delete permanently"
        );
        assert!(TRASHED_SAVE_ERROR.contains("restore it before editing"));
        assert!(TRASHED_BANNER.contains("in the trash"));
    }
}
