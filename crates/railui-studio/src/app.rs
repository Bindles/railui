//! The GPUI Studio window. All editing logic lives in `StudioState`; this file
//! maps pointer events, buttons, and inspector inputs into state calls and
//! paints the result.

use std::time::{Duration, Instant};

use railui_core::{NodeBody, NodeKind, ScreenKind};
use railui_ui::gpui::{
    AnyElement, App, Context, Entity, IntoElement, KeystrokeEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Render, ScrollHandle, Styled, Subscription, Task,
    Window, div, prelude::*, px, rgb, rgba,
};
use railui_ui::gpui_component::{WindowExt, input::AnyInputState};
use railui_ui::{
    ButtonKind, InputState, Theme, button, input_element, input_value, new_input, on_input_change,
};

use crate::canvas;
use crate::panels;
use crate::state::{
    CanvasMetrics, DiskStatus, FieldDraft, PointerPx, StudioError, StudioShortcut, StudioState,
    resolve_shortcut,
};

const CONFLICT_MESSAGE: &str = "File changed on disk. Choose Overwrite or Discard.";

#[derive(Clone, Debug, PartialEq, Eq)]
enum InspectorTarget {
    ScreenTitle,
    NodeText {
        id: String,
    },
    Field {
        id: String,
    },
    Button {
        id: String,
    },
    Search {
        id: String,
    },
    Table {
        id: String,
    },
    /// A selected node with no editable properties (divider).
    NoProperties,
}

struct InspectorControls {
    target: InspectorTarget,
    primary: Option<Entity<InputState>>,
    secondary: Option<Entity<InputState>>,
    _subscriptions: Vec<Subscription>,
}

#[derive(Clone)]
enum StudioDialog {
    NewScreen,
    RenameScreen {
        input: Entity<InputState>,
    },
    DeleteScreen,
    NewResource {
        name: Entity<InputState>,
        table: Entity<InputState>,
        field_name: Entity<InputState>,
        draft: FieldDraft,
    },
    AddField {
        resource: String,
        name: Entity<InputState>,
        default_value: Entity<InputState>,
        draft: FieldDraft,
    },
    RenameTable {
        resource: String,
        current_table: String,
        input: Entity<InputState>,
    },
}

#[derive(Clone, Copy)]
enum FieldFlag {
    Required,
    Unique,
    Searchable,
    InList,
}

pub(crate) struct StudioApp {
    state: StudioState,
    theme: Theme,
    status: Option<String>,
    inspector: Option<InspectorControls>,
    dialog: Option<StudioDialog>,
    dialog_error: Option<String>,
    scroll: ScrollHandle,
    started: Instant,
    first_frame_logged: bool,
    trace: bool,
    close_prompt: bool,
    _poll_task: Option<Task<()>>,
    _shortcut_subscription: Option<Subscription>,
}

fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn kind_label(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Heading => "Heading",
        NodeKind::Text => "Text",
        NodeKind::Field => "Field",
        NodeKind::Button => "Button",
        NodeKind::Search => "Search",
        NodeKind::Table => "Table",
        NodeKind::Divider => "Divider",
    }
}

fn format_errors(errors: &[railui_core::ValidationError]) -> String {
    errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

fn parse_columns(value: &str) -> Option<Vec<String>> {
    let columns: Vec<String> = value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if columns.is_empty() {
        None
    } else {
        Some(columns)
    }
}

fn studio_error_message(err: &StudioError) -> String {
    match err {
        StudioError::Validation(errors) => format_errors(errors),
        _ => err.to_string(),
    }
}

fn flag_label(name: &str, enabled: bool) -> String {
    format!("{name}: {}", if enabled { "On" } else { "Off" })
}

fn input_block(label: &str, state: &Entity<InputState>, theme: Theme) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_1()
        .child(panels::property_label(label.to_string(), theme))
        .child(div().w_full().child(input_element(state)))
        .into_any_element()
}

fn primary_label(target: &InspectorTarget) -> &'static str {
    match target {
        InspectorTarget::ScreenTitle => "Title",
        InspectorTarget::NodeText { .. } => "Text",
        InspectorTarget::Field { .. } => "Field",
        InspectorTarget::Button { .. } => "Label",
        InspectorTarget::Search { .. } => "Placeholder",
        InspectorTarget::Table { .. } => "Columns (comma-separated)",
        InspectorTarget::NoProperties => "",
    }
}

fn secondary_label(target: &InspectorTarget) -> &'static str {
    match target {
        InspectorTarget::Field { .. } => "Label (optional)",
        InspectorTarget::Button { .. } => "Action",
        _ => "",
    }
}

impl StudioApp {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        state: StudioState,
        started: Instant,
    ) -> Self {
        let trace = env_flag("RAILUI_TRACE");
        let initial_status = state.recovery_notice().map(ToOwned::to_owned);
        let mut app = Self {
            state,
            theme: Theme::DARK,
            status: initial_status,
            inspector: None,
            dialog: None,
            dialog_error: None,
            scroll: ScrollHandle::new(),
            started,
            first_frame_logged: false,
            trace,
            close_prompt: false,
            _poll_task: None,
            _shortcut_subscription: None,
        };
        app.install_shortcut_listener(cx);
        app.install_close_handler(window, cx);
        app.refresh_inspector(window, cx);
        app.start_poll_task(window, cx);
        app
    }

    fn install_close_handler(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_window, cx| {
            weak.upgrade()
                .map(|entity| entity.update(cx, |app, cx| app.should_allow_close(cx)))
                .unwrap_or(true)
        });
    }

    /// Window close callback: allow clean windows to close, otherwise show the
    /// in-app Save & Close / Discard & Close / Cancel prompt and interrupt.
    fn should_allow_close(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.state.is_dirty() {
            return true;
        }
        if !self.close_prompt {
            self.close_prompt = true;
            self.set_status("Save or discard your changes before closing.");
            cx.notify();
        }
        false
    }

    fn install_shortcut_listener(&mut self, cx: &mut Context<Self>) {
        let handler = cx.listener(
            |this: &mut StudioApp,
             event: &KeystrokeEvent,
             window: &mut Window,
             cx: &mut Context<StudioApp>| { this.on_keystroke(event, window, cx) },
        );
        let subscription = cx.intercept_keystrokes(move |event: &KeystrokeEvent, window, cx| {
            handler(event, window, cx);
        });
        self._shortcut_subscription = Some(subscription);
    }

    fn inspector_input_focused(&self, window: &Window, cx: &App) -> bool {
        let Some(controls) = &self.inspector else {
            return false;
        };
        [controls.primary.as_ref(), controls.secondary.as_ref()]
            .into_iter()
            .flatten()
            .any(|input| {
                AnyInputState::from(input.clone())
                    .focus_handle(cx)
                    .is_focused(window)
            })
    }

    fn on_keystroke(
        &mut self,
        event: &KeystrokeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        if self.close_prompt {
            cx.stop_propagation();
            if keystroke.key.eq_ignore_ascii_case("escape") && !keystroke.modifiers.alt {
                self.on_close_cancel(cx);
            }
            return;
        }
        if self.dialog.is_some() {
            if keystroke.key.eq_ignore_ascii_case("escape") && !keystroke.modifiers.alt {
                cx.stop_propagation();
                self.close_dialog(cx);
            }
            return;
        }
        let text_input_focused =
            window.has_focused_input(cx) || self.inspector_input_focused(window, cx);
        let Some(shortcut) = resolve_shortcut(
            &keystroke.key,
            keystroke.modifiers.control,
            keystroke.modifiers.shift,
            keystroke.modifiers.alt,
            text_input_focused,
        ) else {
            return;
        };
        cx.stop_propagation();
        self.perform_shortcut(shortcut, window, cx);
    }

    fn perform_shortcut(
        &mut self,
        shortcut: StudioShortcut,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match shortcut {
            StudioShortcut::Save => self.on_save(cx),
            StudioShortcut::Undo => self.on_undo(window, cx),
            StudioShortcut::Redo => self.on_redo(window, cx),
            StudioShortcut::Delete => self.on_delete(window, cx),
            StudioShortcut::Escape => self.on_escape(window, cx),
        }
    }

    fn on_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.drag_preview().is_some() {
            self.state.cancel_pointer();
            self.clear_status_unless_conflict();
            cx.notify();
        } else if self.state.selection().is_some() {
            self.state.select(None);
            self.clear_status_unless_conflict();
            self.refresh_inspector(window, cx);
            cx.notify();
        }
    }

    fn metrics(&self, window: &Window) -> CanvasMetrics {
        let viewport_width = f32::from(window.viewport_size().width);
        let scroll_offset_y = f32::from(self.scroll.offset().y);
        canvas::canvas_metrics(viewport_width, scroll_offset_y)
    }

    fn set_status(&mut self, message: impl Into<String>) {
        self.status = Some(message.into());
    }

    fn start_poll_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let keep_going = this
                    .update_in(cx, |this: &mut StudioApp, window, cx| {
                        let status = this.state.poll_external_change();
                        match status {
                            Ok(DiskStatus::Reloaded) => {
                                this.set_status("Reloaded from disk.");
                                this.refresh_inspector(window, cx);
                                cx.notify();
                            }
                            Ok(DiskStatus::Conflict) => {
                                if this.status.as_deref() != Some(CONFLICT_MESSAGE) {
                                    this.set_status(CONFLICT_MESSAGE);
                                    cx.notify();
                                }
                            }
                            Ok(DiskStatus::Unchanged) => {}
                            Err(err) => {
                                let message = format!("Disk check failed: {err}");
                                if this.status.as_deref() != Some(message.as_str()) {
                                    this.set_status(message);
                                    cx.notify();
                                }
                            }
                        }
                        if let Err(err) = this.state.write_recovery() {
                            let message = format!("Recovery write failed: {err}");
                            if this.status.as_deref() != Some(message.as_str()) {
                                this.set_status(message);
                                cx.notify();
                            }
                        }
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
            }
        });
        self._poll_task = Some(task);
    }

    fn refresh_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target;
        let mut primary_spec: Option<(&'static str, String, &'static str)> = None;
        let mut secondary_spec: Option<(&'static str, String, &'static str)> = None;

        if let Some(node) = self.state.selected_node().cloned() {
            let id = node.id.clone();
            match &node.body {
                NodeBody::Heading { text } | NodeBody::Text { text } => {
                    target = InspectorTarget::NodeText { id };
                    primary_spec = Some(("Text", text.clone(), "Text"));
                }
                NodeBody::Field { field, label } => {
                    target = InspectorTarget::Field { id };
                    primary_spec = Some(("Field", field.clone(), "Field name"));
                    secondary_spec = Some((
                        "Label (optional)",
                        label.clone().unwrap_or_default(),
                        "Label",
                    ));
                }
                NodeBody::Button { label, action } => {
                    target = InspectorTarget::Button { id };
                    primary_spec = Some(("Label", label.clone(), "Button label"));
                    secondary_spec =
                        Some(("Action", action.clone(), "save_record, back, posts.publish"));
                }
                NodeBody::Search { placeholder } => {
                    target = InspectorTarget::Search { id };
                    primary_spec = Some((
                        "Placeholder",
                        placeholder.clone().unwrap_or_default(),
                        "Search posts",
                    ));
                }
                NodeBody::Table { columns } => {
                    target = InspectorTarget::Table { id };
                    primary_spec = Some((
                        "Columns",
                        columns
                            .as_ref()
                            .map(|cols| cols.join(", "))
                            .unwrap_or_default(),
                        "Empty = default list fields",
                    ));
                }
                NodeBody::Divider => {
                    target = InspectorTarget::NoProperties;
                }
            }
        } else {
            target = InspectorTarget::ScreenTitle;
            primary_spec = Some(("Title", self.state.screen().title.clone(), "Screen title"));
        }

        let primary =
            primary_spec.map(|(_, value, placeholder)| new_input(window, cx, &value, placeholder));
        let secondary = secondary_spec
            .map(|(_, value, placeholder)| new_input(window, cx, &value, placeholder));

        let mut subscriptions = Vec::new();
        if let Some(entity) = &primary {
            subscriptions.push(on_input_change(cx, entity, |this, cx| {
                this.on_primary_change(cx)
            }));
        }
        if let Some(entity) = &secondary {
            subscriptions.push(on_input_change(cx, entity, |this, cx| {
                this.on_secondary_change(cx)
            }));
        }
        self.inspector = Some(InspectorControls {
            target,
            primary,
            secondary,
            _subscriptions: subscriptions,
        });
    }

    fn on_primary_change(&mut self, cx: &mut Context<Self>) {
        let Some(primary) = self
            .inspector
            .as_ref()
            .and_then(|controls| controls.primary.clone())
        else {
            return;
        };
        let value = input_value(&primary, cx);
        let Some(target) = self
            .inspector
            .as_ref()
            .map(|controls| controls.target.clone())
        else {
            return;
        };
        match target {
            InspectorTarget::ScreenTitle => self.state.set_screen_title(value),
            InspectorTarget::NodeText { id } => {
                let _ = self.state.set_node_text(&id, value);
            }
            InspectorTarget::Field { id } => {
                let label = self
                    .inspector
                    .as_ref()
                    .and_then(|controls| controls.secondary.as_ref())
                    .map(|secondary| input_value(secondary, cx));
                let _ = self.state.set_field_binding(&id, value, label);
            }
            InspectorTarget::Button { id } => {
                let _ = self.state.set_button_label(&id, value);
            }
            InspectorTarget::Search { id } => {
                let _ = self.state.set_search_placeholder(&id, value);
            }
            InspectorTarget::Table { id } => {
                let _ = self.state.set_table_columns(&id, parse_columns(&value));
            }
            InspectorTarget::NoProperties => {}
        }
        cx.notify();
    }

    fn on_secondary_change(&mut self, cx: &mut Context<Self>) {
        let Some(secondary) = self
            .inspector
            .as_ref()
            .and_then(|controls| controls.secondary.clone())
        else {
            return;
        };
        let value = input_value(&secondary, cx);
        let Some(target) = self
            .inspector
            .as_ref()
            .map(|controls| controls.target.clone())
        else {
            return;
        };
        match target {
            InspectorTarget::Field { id } => {
                let field = self
                    .inspector
                    .as_ref()
                    .and_then(|controls| controls.primary.as_ref())
                    .map(|primary| input_value(primary, cx))
                    .unwrap_or_default();
                let label = if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                };
                let _ = self.state.set_field_binding(&id, field, label);
            }
            InspectorTarget::Button { id } => {
                let _ = self.state.set_button_action(&id, value);
            }
            _ => {}
        }
        cx.notify();
    }

    fn clear_status_unless_conflict(&mut self) {
        if self.state.disk_status() != DiskStatus::Conflict {
            self.status = None;
        }
    }

    // ---- Pointer handlers -------------------------------------------------

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let metrics = self.metrics(window);
        let pointer = PointerPx::new(f32::from(event.position.x), f32::from(event.position.y));
        self.state.pointer_down(pointer, &metrics);
        self.clear_status_unless_conflict();
        self.refresh_inspector(window, cx);
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.drag_preview().is_none() {
            return;
        }
        let metrics = self.metrics(window);
        let pointer = PointerPx::new(f32::from(event.position.x), f32::from(event.position.y));
        self.state.pointer_move(pointer, &metrics);
        cx.notify();
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let metrics = self.metrics(window);
        let pointer = PointerPx::new(f32::from(event.position.x), f32::from(event.position.y));
        self.state.pointer_up(pointer, &metrics);
        self.refresh_inspector(window, cx);
        cx.notify();
    }

    fn on_mouse_up_out(&mut self, cx: &mut Context<Self>) {
        self.state.cancel_pointer();
        cx.notify();
    }

    // ---- Toolbar and panel handlers --------------------------------------

    fn on_switch_screen(&mut self, screen_id: String, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.switch_screen(&screen_id) {
            Ok(()) => {
                self.status = self.state.recovery_notice().map(ToOwned::to_owned);
                self.refresh_inspector(window, cx);
            }
            Err(StudioError::UnsavedChanges) => {
                self.set_status("Save or discard the current screen before switching.");
            }
            Err(err) => self.set_status(err.to_string()),
        }
        cx.notify();
    }

    fn step_screen(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let screens = self.state.screens().to_vec();
        if screens.len() < 2 {
            self.set_status("This project has only one screen.");
            cx.notify();
            return;
        }
        let current_id = self.state.screen().id.clone();
        let current_index = screens
            .iter()
            .position(|entry| entry.id == current_id)
            .unwrap_or(0) as isize;
        let next_index = (current_index + delta).rem_euclid(screens.len() as isize) as usize;
        let next_id = screens[next_index].id.clone();
        self.on_switch_screen(next_id, window, cx);
    }

    fn on_add_node(&mut self, kind: NodeKind, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.add_node(kind) {
            Ok(_) => {
                self.status = None;
                self.refresh_inspector(window, cx);
            }
            Err(err) => self.set_status(err.to_string()),
        }
        cx.notify();
    }

    fn on_select_node(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.state.select(Some(&id));
        self.clear_status_unless_conflict();
        self.refresh_inspector(window, cx);
        cx.notify();
    }

    fn on_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.undo() {
            self.status = None;
            self.refresh_inspector(window, cx);
        } else {
            self.set_status("Nothing to undo.");
        }
        cx.notify();
    }

    fn on_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.redo() {
            self.status = None;
            self.refresh_inspector(window, cx);
        } else {
            self.set_status("Nothing to redo.");
        }
        cx.notify();
    }

    fn on_save(&mut self, cx: &mut Context<Self>) {
        let status = match self.state.save() {
            Ok(_) => "Saved.".to_string(),
            Err(StudioError::Validation(errors)) => format_errors(&errors),
            Err(StudioError::ExternalChange) => CONFLICT_MESSAGE.to_string(),
            Err(err) => err.to_string(),
        };
        self.set_status(status);
        cx.notify();
    }

    fn on_close_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.save() {
            Ok(_) => {
                self.close_prompt = false;
                self.set_status("Saved.");
                cx.notify();
                window.remove_window();
            }
            Err(StudioError::Validation(errors)) => {
                self.set_status(format_errors(&errors));
                cx.notify();
            }
            Err(StudioError::ExternalChange) => {
                self.set_status(CONFLICT_MESSAGE);
                cx.notify();
            }
            Err(err) => {
                self.set_status(err.to_string());
                cx.notify();
            }
        }
    }

    fn on_close_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.discard_changes() {
            Ok(()) => {
                self.close_prompt = false;
                self.status = None;
                cx.notify();
                window.remove_window();
            }
            Err(err) => {
                self.set_status(err.to_string());
                cx.notify();
            }
        }
    }

    fn on_close_cancel(&mut self, cx: &mut Context<Self>) {
        self.close_prompt = false;
        if self.status.as_deref() == Some("Save or discard your changes before closing.") {
            self.status = None;
        }
        cx.notify();
    }

    fn on_overwrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.save_overwrite() {
            Ok(_) => self.set_status("Saved. External file overwritten."),
            Err(StudioError::Validation(errors)) => self.set_status(format_errors(&errors)),
            Err(err) => self.set_status(err.to_string()),
        }
        cx.notify();
        let _ = window;
    }

    fn on_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.discard_changes() {
            Ok(()) => {
                self.status = Some("Changes discarded. Loaded the file from disk.".to_string());
                self.refresh_inspector(window, cx);
            }
            Err(err) => self.set_status(err.to_string()),
        }
        cx.notify();
    }

    fn on_reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.reload_if_clean() {
            Ok(DiskStatus::Reloaded) => {
                self.status = Some("Reloaded from disk.".to_string());
                self.refresh_inspector(window, cx);
            }
            Ok(DiskStatus::Conflict) => self.set_status(CONFLICT_MESSAGE),
            Ok(DiskStatus::Unchanged) => self.set_status("Already up to date."),
            Err(err) => self.set_status(err.to_string()),
        }
        cx.notify();
    }

    fn on_duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.selection().is_none() {
            self.set_status("Select a component first.");
            cx.notify();
            return;
        }
        match self.state.duplicate_selected() {
            Ok(_) => {
                self.status = None;
                self.refresh_inspector(window, cx);
            }
            Err(err) => self.set_status(err.to_string()),
        }
        cx.notify();
    }

    fn on_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.selection().is_none() {
            self.set_status("Select a component first.");
            cx.notify();
            return;
        }
        match self.state.delete_selected() {
            Ok(()) => {
                self.status = None;
                self.refresh_inspector(window, cx);
            }
            Err(err) => self.set_status(err.to_string()),
        }
        cx.notify();
    }

    fn on_table_default(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self
            .inspector
            .as_ref()
            .map(|controls| controls.target.clone())
        else {
            return;
        };
        if let InspectorTarget::Table { id } = target {
            match self.state.set_table_columns(&id, None) {
                Ok(()) => self.status = Some("Using default columns.".to_string()),
                Err(err) => self.set_status(err.to_string()),
            }
            self.refresh_inspector(window, cx);
        }
        cx.notify();
    }

    fn close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        self.dialog_error = None;
        cx.notify();
    }

    fn open_new_screen_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = Some(StudioDialog::NewScreen);
        self.dialog_error = None;
        self.status = None;
        cx.notify();
    }

    fn open_rename_screen_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.state.screen().title.clone();
        let input = new_input(window, cx, &title, "Screen title");
        self.dialog = Some(StudioDialog::RenameScreen { input });
        self.dialog_error = None;
        self.status = None;
        cx.notify();
    }

    fn open_delete_screen_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = Some(StudioDialog::DeleteScreen);
        self.dialog_error = None;
        self.status = None;
        cx.notify();
    }

    fn open_new_resource_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = new_input(window, cx, "", "Resource name, e.g. Category");
        let table = new_input(window, cx, "", "Table name (optional)");
        let field_name = new_input(window, cx, "name", "First field name");
        self.dialog = Some(StudioDialog::NewResource {
            name,
            table,
            field_name,
            draft: FieldDraft::new("name", railui_core::FieldType::Text),
        });
        self.dialog_error = None;
        self.status = None;
        cx.notify();
    }

    fn open_add_field_dialog(
        &mut self,
        resource: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = new_input(window, cx, "", "Field name");
        let default_value = new_input(window, cx, "", "Default (optional)");
        self.dialog = Some(StudioDialog::AddField {
            resource,
            name,
            default_value,
            draft: FieldDraft::new("", railui_core::FieldType::Text),
        });
        self.dialog_error = None;
        self.status = None;
        cx.notify();
    }

    fn open_rename_table_dialog(
        &mut self,
        resource: String,
        current_table: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = new_input(window, cx, &current_table, "New table name");
        self.dialog = Some(StudioDialog::RenameTable {
            resource,
            current_table,
            input,
        });
        self.dialog_error = None;
        self.status = None;
        cx.notify();
    }

    fn cycle_field_type(&mut self, cx: &mut Context<Self>) {
        match &mut self.dialog {
            Some(StudioDialog::NewResource { draft, .. })
            | Some(StudioDialog::AddField { draft, .. }) => {
                draft.cycle_type();
            }
            _ => return,
        }
        self.dialog_error = None;
        cx.notify();
    }

    fn toggle_field_flag(&mut self, flag: FieldFlag, cx: &mut Context<Self>) {
        if let Some(StudioDialog::AddField { draft, .. }) = &mut self.dialog {
            match flag {
                FieldFlag::Required => draft.required = !draft.required,
                FieldFlag::Unique => draft.unique = !draft.unique,
                FieldFlag::Searchable => {
                    if draft.ty.is_text_like() {
                        draft.searchable = !draft.searchable;
                    }
                }
                FieldFlag::InList => draft.in_list = !draft.in_list,
            }
            self.dialog_error = None;
            cx.notify();
        }
    }

    fn on_create_screen(
        &mut self,
        resource: String,
        kind: ScreenKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.state.create_screen(&resource, kind) {
            Ok(id) => {
                self.dialog = None;
                self.dialog_error = None;
                self.status = Some(format!("Created screen {id}."));
                self.refresh_inspector(window, cx);
            }
            Err(err) => {
                let message = studio_error_message(&err);
                self.status = Some(message.clone());
                self.dialog_error = Some(message);
            }
        }
        cx.notify();
    }

    fn on_rename_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(StudioDialog::RenameScreen { input }) = self.dialog.clone() else {
            return;
        };
        let title = input_value(&input, cx).trim().to_string();
        if title.is_empty() {
            self.dialog_error = Some("Screen title must not be empty.".to_string());
            cx.notify();
            return;
        }
        if title != self.state.screen().title {
            self.state.set_screen_title(title);
            self.status = Some("Renamed. Save to write the change.".to_string());
            self.refresh_inspector(window, cx);
        } else {
            self.status = None;
        }
        self.dialog = None;
        self.dialog_error = None;
        cx.notify();
    }

    fn on_delete_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.state.delete_current_screen() {
            Ok(id) => {
                self.dialog = None;
                self.dialog_error = None;
                self.status = Some(format!("Deleted screen {id}."));
                self.refresh_inspector(window, cx);
            }
            Err(err) => {
                let message = studio_error_message(&err);
                self.status = Some(message.clone());
                self.dialog_error = Some(message);
            }
        }
        cx.notify();
    }

    fn on_create_resource(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(StudioDialog::NewResource {
            name,
            table,
            field_name,
            mut draft,
        }) = self.dialog.clone()
        else {
            return;
        };
        let resource_name = input_value(&name, cx).trim().to_string();
        let table_value = input_value(&table, cx).trim().to_string();
        let first_field = input_value(&field_name, cx).trim().to_string();
        draft.name = if first_field.is_empty() {
            "name".to_string()
        } else {
            first_field
        };
        let field = match draft.to_field() {
            Ok(field) => field,
            Err(message) => {
                self.status = Some(message.clone());
                self.dialog_error = Some(message);
                cx.notify();
                return;
            }
        };
        let table_opt = (!table_value.is_empty()).then_some(table_value.as_str());
        match self.state.create_resource(&resource_name, table_opt, field) {
            Ok(id) => {
                self.dialog = None;
                self.dialog_error = None;
                self.status = Some(format!(
                    "Created resource and screens. Opened {id}. Run `railui migrate` and restart the app."
                ));
                self.refresh_inspector(window, cx);
            }
            Err(err) => {
                let message = studio_error_message(&err);
                self.status = Some(message.clone());
                self.dialog_error = Some(message);
            }
        }
        cx.notify();
    }

    fn on_add_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(StudioDialog::AddField {
            resource,
            name,
            default_value,
            mut draft,
        }) = self.dialog.clone()
        else {
            return;
        };
        draft.name = input_value(&name, cx).trim().to_string();
        draft.default_text = input_value(&default_value, cx);
        let field = match draft.to_field() {
            Ok(field) => field,
            Err(message) => {
                self.status = Some(message.clone());
                self.dialog_error = Some(message);
                cx.notify();
                return;
            }
        };
        match self.state.add_field(&resource, field) {
            Ok(()) => {
                self.dialog = None;
                self.dialog_error = None;
                self.status = Some(format!(
                    "Added the field to {resource}. Run `railui migrate` and restart the app."
                ));
                self.refresh_inspector(window, cx);
            }
            Err(err) => {
                let message = studio_error_message(&err);
                self.status = Some(message.clone());
                self.dialog_error = Some(message);
            }
        }
        cx.notify();
    }

    fn on_rename_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(StudioDialog::RenameTable {
            resource,
            current_table,
            input,
        }) = self.dialog.clone()
        else {
            return;
        };
        let new_table = input_value(&input, cx).trim().to_string();
        if new_table.is_empty() {
            self.dialog_error = Some("Table name must not be empty.".to_string());
            cx.notify();
            return;
        }
        if new_table == current_table {
            self.dialog = None;
            self.dialog_error = None;
            self.status = None;
            cx.notify();
            return;
        }
        match self.state.rename_resource_table(&resource, &new_table) {
            Ok(()) => {
                self.dialog = None;
                self.dialog_error = None;
                self.status = Some(format!(
                    "Renamed table to {new_table}. Screen files and a migration were written. Run `railui migrate` and restart the app."
                ));
                self.refresh_inspector(window, cx);
            }
            Err(err) => {
                let message = studio_error_message(&err);
                self.status = Some(message.clone());
                self.dialog_error = Some(message);
            }
        }
        cx.notify();
    }

    // ---- Rendering --------------------------------------------------------

    fn render_top_bar(&mut self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let title = format!("{} — {}", self.state.screen().id, self.state.screen().title);
        let dirty = self.state.is_dirty();
        let dirty_text = if dirty { "Unsaved" } else { "Saved" };
        let dirty_color = if dirty { theme.danger } else { theme.success };

        div()
            .w_full()
            .h(px(canvas::TOP_BAR_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .bg(rgb(theme.panel))
            .border_b_1()
            .border_color(rgb(theme.border))
            .child(button(
                "studio-prev",
                "Prev",
                ButtonKind::Ghost,
                theme,
                cx.listener(|this, _ev, window, cx| this.step_screen(-1, window, cx)),
            ))
            .child(button(
                "studio-next",
                "Next",
                ButtonKind::Ghost,
                theme,
                cx.listener(|this, _ev, window, cx| this.step_screen(1, window, cx)),
            ))
            .child(
                div().flex_grow(1.0).overflow_hidden().child(
                    div()
                        .text_sm()
                        .text_color(rgb(theme.text))
                        .text_ellipsis()
                        .child(title),
                ),
            )
            .child(panels::pill(dirty_text, dirty_color, theme))
            .child(button(
                "studio-undo",
                "Undo",
                ButtonKind::Ghost,
                theme,
                cx.listener(|this, _ev, window, cx| this.on_undo(window, cx)),
            ))
            .child(button(
                "studio-redo",
                "Redo",
                ButtonKind::Ghost,
                theme,
                cx.listener(|this, _ev, window, cx| this.on_redo(window, cx)),
            ))
            .child(button(
                "studio-save",
                "Save",
                ButtonKind::Primary,
                theme,
                cx.listener(|this, _ev, _window, cx| this.on_save(cx)),
            ))
            .child(button(
                "studio-discard",
                "Discard",
                ButtonKind::Secondary,
                theme,
                cx.listener(|this, _ev, window, cx| this.on_discard(window, cx)),
            ))
            .child(button(
                "studio-reload",
                "Reload",
                ButtonKind::Ghost,
                theme,
                cx.listener(|this, _ev, window, cx| this.on_reload(window, cx)),
            ))
            .into_any_element()
    }

    fn render_left_panel(&mut self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let screens = self.state.screens().to_vec();
        let resources = self.state.schema().resources.clone();
        let current_id = self.state.screen().id.clone();
        let layers: Vec<(String, NodeKind)> = self
            .state
            .screen()
            .nodes
            .iter()
            .rev()
            .map(|node| (node.id.clone(), node.kind()))
            .collect();
        let selected = self.state.selection().map(ToOwned::to_owned);

        let mut panel = div()
            .w(px(canvas::LEFT_PANEL_WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .px_3()
            .pb_3()
            .bg(rgb(theme.panel))
            .border_r_1()
            .border_color(rgb(theme.border))
            .id("studio-left-panel")
            .overflow_y_scroll();

        panel = panel.child(panels::section_label("Screens", theme));
        panel = panel.child(
            div()
                .flex()
                .gap_1()
                .child(button(
                    "studio-screen-new",
                    "New",
                    ButtonKind::Secondary,
                    theme,
                    cx.listener(|this, _ev, _window, cx| this.open_new_screen_dialog(cx)),
                ))
                .child(button(
                    "studio-screen-rename",
                    "Rename",
                    ButtonKind::Ghost,
                    theme,
                    cx.listener(|this, _ev, window, cx| this.open_rename_screen_dialog(window, cx)),
                ))
                .child(button(
                    "studio-screen-delete",
                    "Delete",
                    ButtonKind::Ghost,
                    theme,
                    cx.listener(|this, _ev, _window, cx| this.open_delete_screen_dialog(cx)),
                )),
        );
        for (index, entry) in screens.iter().enumerate() {
            let active = entry.id == current_id;
            let click_id = entry.id.clone();
            panel = panel.child(
                div()
                    .id(("screen-entry", index))
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if active { theme.surface } else { theme.panel }))
                    .text_color(rgb(if active { theme.accent } else { theme.text }))
                    .hover(move |style| style.bg(rgb(theme.surface)))
                    .on_click(cx.listener(move |this, _ev, window, cx| {
                        this.on_switch_screen(click_id.clone(), window, cx)
                    }))
                    .child(div().text_sm().child(entry.id.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.muted))
                            .child(entry.title.clone()),
                    ),
            );
        }

        panel = panel.child(panels::separator(theme));
        panel = panel.child(panels::section_label("Schema", theme));
        panel = panel.child(button(
            "studio-resource-new",
            "+ Resource",
            ButtonKind::Secondary,
            theme,
            cx.listener(|this, _ev, window, cx| this.open_new_resource_dialog(window, cx)),
        ));
        if resources.is_empty() {
            panel = panel.child(panels::hint("No resources yet.", theme));
        }
        for (index, resource) in resources.iter().enumerate() {
            let resource_name = resource.name.clone();
            let rename_resource = resource.name.clone();
            let current_table = resource.table.clone();
            let fields: Vec<&str> = resource.fields.iter().map(|f| f.name.as_str()).collect();
            panel = panel.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(theme.text))
                                    .child(format!("{} ({})", resource.name, resource.table)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(button(
                                        format!("studio-field-add-{index}"),
                                        "+ Field",
                                        ButtonKind::Ghost,
                                        theme,
                                        cx.listener(move |this, _ev, window, cx| {
                                            this.open_add_field_dialog(
                                                resource_name.clone(),
                                                window,
                                                cx,
                                            )
                                        }),
                                    ))
                                    .child(button(
                                        format!("studio-table-rename-{index}"),
                                        "Rename table",
                                        ButtonKind::Ghost,
                                        theme,
                                        cx.listener(move |this, _ev, window, cx| {
                                            this.open_rename_table_dialog(
                                                rename_resource.clone(),
                                                current_table.clone(),
                                                window,
                                                cx,
                                            )
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.muted))
                            .child(fields.join(", ")),
                    ),
            );
        }

        panel = panel.child(panels::separator(theme));
        panel = panel.child(panels::section_label("Components", theme));
        for (index, kind) in NodeKind::ALL.into_iter().enumerate() {
            panel =
                panel.child(
                    div()
                        .id(("palette-entry", index))
                        .w_full()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .text_sm()
                        .text_color(rgb(theme.text))
                        .bg(rgb(theme.panel))
                        .hover(move |style| style.bg(rgb(theme.surface)))
                        .on_click(cx.listener(move |this, _ev, window, cx| {
                            this.on_add_node(kind, window, cx)
                        }))
                        .child(format!("+ {}", kind_label(kind))),
                );
        }

        panel = panel.child(panels::separator(theme));
        panel = panel.child(panels::section_label("Layers", theme));
        if layers.is_empty() {
            panel = panel.child(panels::hint("No components yet.", theme));
        }
        for (index, (id, kind)) in layers.into_iter().enumerate() {
            let active = selected.as_deref() == Some(id.as_str());
            let click_id = id.clone();
            panel = panel.child(
                div()
                    .id(("layer-entry", index))
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_sm()
                    .flex()
                    .gap_2()
                    .items_center()
                    .bg(rgb(if active { theme.surface } else { theme.panel }))
                    .text_color(rgb(if active { theme.accent } else { theme.text }))
                    .hover(move |style| style.bg(rgb(theme.surface)))
                    .on_click(cx.listener(move |this, _ev, window, cx| {
                        this.on_select_node(click_id.clone(), window, cx)
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme.muted))
                            .child(kind_label(kind)),
                    )
                    .child(div().child(id)),
            );
        }
        panel.into_any_element()
    }

    fn render_inspector(&mut self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let target = self
            .inspector
            .as_ref()
            .map(|controls| controls.target.clone());
        let caption = self
            .state
            .selected_node()
            .map(|node| format!("{} · {}", kind_label(node.kind()), node.id));
        let node_selected = self.state.selection().is_some();
        let diagnostics = self.state.diagnostics().to_vec();

        let mut panel = div()
            .w(px(canvas::RIGHT_PANEL_WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(theme.panel))
            .border_l_1()
            .border_color(rgb(theme.border))
            .id("studio-inspector")
            .overflow_y_scroll();

        panel = panel.child(panels::section_label("Inspector", theme));

        match &target {
            None => {
                panel = panel.child(panels::hint(
                    "Select a component on the canvas to edit its properties.",
                    theme,
                ));
            }
            Some(InspectorTarget::NoProperties) => {
                if let Some(caption) = &caption {
                    panel = panel.child(panels::property_label(caption.clone(), theme));
                }
                panel = panel.child(panels::hint(
                    "This component has no editable properties.",
                    theme,
                ));
            }
            Some(InspectorTarget::ScreenTitle) => {
                panel = panel.child(panels::hint(
                    "No component selected. Edit the screen title.",
                    theme,
                ));
            }
            Some(_) => {
                if let Some(caption) = &caption {
                    panel = panel.child(panels::property_label(caption.clone(), theme));
                }
            }
        }

        if let Some(controls) = &self.inspector {
            if let Some(primary) = &controls.primary {
                panel = panel.child(input_block(primary_label(&controls.target), primary, theme));
            }
            if let Some(secondary) = &controls.secondary {
                panel = panel.child(input_block(
                    secondary_label(&controls.target),
                    secondary,
                    theme,
                ));
            }
        }

        if matches!(target, Some(InspectorTarget::Table { .. })) {
            panel = panel.child(button(
                "studio-table-default",
                "Use default columns",
                ButtonKind::Secondary,
                theme,
                cx.listener(|this, _ev, window, cx| this.on_table_default(window, cx)),
            ));
        }

        if node_selected {
            panel = panel.child(panels::separator(theme));
            panel = panel.child(
                div()
                    .flex()
                    .gap_2()
                    .child(button(
                        "studio-duplicate",
                        "Duplicate",
                        ButtonKind::Secondary,
                        theme,
                        cx.listener(|this, _ev, window, cx| this.on_duplicate(window, cx)),
                    ))
                    .child(button(
                        "studio-delete",
                        "Delete",
                        ButtonKind::Danger,
                        theme,
                        cx.listener(|this, _ev, window, cx| this.on_delete(window, cx)),
                    )),
            );
        }

        if !diagnostics.is_empty() {
            panel = panel.child(panels::separator(theme));
            panel = panel.child(panels::section_label("Diagnostics", theme));
            for error in &diagnostics {
                panel = panel.child(panels::diagnostic(error.to_string(), theme));
            }
        }

        panel.into_any_element()
    }

    fn render_canvas(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width = f32::from(window.viewport_size().width);
        let page_width = canvas::page_width_for_viewport(viewport_width);
        let page_height = self.state.page_height_px();
        let grid = canvas::render_grid(&self.state, theme);
        let nodes = canvas::render_nodes(&self.state, theme);
        let overlays = canvas::render_overlays(&self.state, theme);

        let mut page = div()
            .id("studio-page")
            .relative()
            .w(px(page_width))
            .h(px(page_height))
            .bg(rgb(theme.panel))
            .border_1()
            .border_color(rgb(theme.border))
            .rounded_md()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(event, window, cx)
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.on_mouse_move(event, window, cx)
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.on_mouse_up(event, window, cx)
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| this.on_mouse_up_out(cx)),
            );
        for child in grid {
            page = page.child(child);
        }
        for node in nodes {
            page = page.child(node);
        }
        for overlay in overlays {
            page = page.child(overlay);
        }

        let viewport = div()
            .id("studio-canvas-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(div().pt(px(12.0)).pl(px(16.0)).pb(px(16.0)).child(page));

        div()
            .flex_grow(1.0)
            .h_full()
            .overflow_hidden()
            .bg(rgb(theme.bg))
            .child(viewport)
            .into_any_element()
    }

    fn render_status_bar(&mut self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let path = self.state.screen_path().display().to_string();
        let dirty = self.state.is_dirty();
        let conflict = self.state.disk_status() == DiskStatus::Conflict;
        let status = self.status.clone();

        let mut bar = div()
            .w_full()
            .h(px(canvas::STATUS_BAR_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .bg(rgb(theme.panel))
            .border_t_1()
            .border_color(rgb(theme.border))
            .text_xs()
            .text_color(rgb(theme.muted))
            .child(
                div()
                    .max_w(px(200.0))
                    .overflow_hidden()
                    .truncate()
                    .child(path),
            );

        if let Some(message) = status {
            let color = if conflict { theme.danger } else { theme.text };
            bar = bar.child(
                div()
                    .flex_grow(1.0)
                    .overflow_hidden()
                    .truncate()
                    .text_color(rgb(color))
                    .child(message),
            );
        } else {
            bar = bar.child(div().flex_grow(1.0));
        }

        if conflict {
            bar = bar
                .child(
                    div()
                        .id("studio-overwrite")
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(theme.danger))
                        .text_color(rgb(theme.accent_text))
                        .cursor_pointer()
                        .on_click(
                            cx.listener(|this, _ev, window, cx| this.on_overwrite(window, cx)),
                        )
                        .child("Overwrite"),
                )
                .child(
                    div()
                        .id("studio-conflict-discard")
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(theme.surface))
                        .text_color(rgb(theme.text))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _ev, window, cx| this.on_discard(window, cx)))
                        .child("Discard"),
                );
        } else {
            bar = bar.child(panels::pill(
                if dirty { "unsaved" } else { "saved" },
                if dirty { theme.muted } else { theme.success },
                theme,
            ));
        }

        bar.into_any_element()
    }

    fn render_dialog(&mut self, theme: Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.dialog.clone()?;
        let error = self.dialog_error.clone();
        let (title, content, actions): (&str, AnyElement, AnyElement) = match dialog {
            StudioDialog::NewScreen => {
                let missing = self.state.missing_screens();
                let mut list = div()
                    .id("studio-dialog-screen-list")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .max_h(px(420.0))
                    .overflow_y_scroll();
                if missing.is_empty() {
                    list = list.child(panels::hint(
                        "Every resource already has list, new, and edit screens.",
                        theme,
                    ));
                }
                for (index, (resource, kind)) in missing.into_iter().enumerate() {
                    let click_resource = resource.clone();
                    list = list.child(button(
                        format!("studio-new-screen-{index}"),
                        format!("{} — {} screen", resource, kind.as_str()),
                        ButtonKind::Secondary,
                        theme,
                        cx.listener(move |this, _ev, window, cx| {
                            this.on_create_screen(click_resource.clone(), kind, window, cx)
                        }),
                    ));
                }
                let actions = div().flex().justify_end().child(button(
                    "studio-dialog-cancel",
                    "Cancel",
                    ButtonKind::Ghost,
                    theme,
                    cx.listener(|this, _ev, _window, cx| this.close_dialog(cx)),
                ));
                (
                    "New screen",
                    list.into_any_element(),
                    actions.into_any_element(),
                )
            }
            StudioDialog::RenameScreen { input } => {
                let content = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(panels::hint(
                        "Renaming changes the screen title only. To change screen ids and file names, rename the resource table.",
                        theme,
                    ))
                    .child(input_block("Title", &input, theme))
                    .into_any_element();
                let actions = div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button(
                        "studio-dialog-cancel",
                        "Cancel",
                        ButtonKind::Ghost,
                        theme,
                        cx.listener(|this, _ev, _window, cx| this.close_dialog(cx)),
                    ))
                    .child(button(
                        "studio-dialog-rename",
                        "Rename",
                        ButtonKind::Primary,
                        theme,
                        cx.listener(|this, _ev, window, cx| this.on_rename_screen(window, cx)),
                    ))
                    .into_any_element();
                ("Rename screen", content, actions)
            }
            StudioDialog::DeleteScreen => {
                let id = self.state.screen().id.clone();
                let content = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(panels::hint(
                        format!(
                            "Delete screens/{id}.json? The screen file is removed and this cannot be undone."
                        ),
                        theme,
                    ))
                    .into_any_element();
                let actions = div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button(
                        "studio-dialog-cancel",
                        "Cancel",
                        ButtonKind::Ghost,
                        theme,
                        cx.listener(|this, _ev, _window, cx| this.close_dialog(cx)),
                    ))
                    .child(button(
                        "studio-dialog-delete",
                        "Delete screen",
                        ButtonKind::Danger,
                        theme,
                        cx.listener(|this, _ev, window, cx| this.on_delete_screen(window, cx)),
                    ))
                    .into_any_element();
                ("Delete screen", content, actions)
            }
            StudioDialog::NewResource {
                name,
                table,
                field_name,
                draft,
            } => {
                let content = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(input_block("Resource name", &name, theme))
                    .child(input_block("Table (optional)", &table, theme))
                    .child(input_block("First field name", &field_name, theme))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(button(
                                "studio-dialog-field-type",
                                format!("Type: {}", draft.ty),
                                ButtonKind::Secondary,
                                theme,
                                cx.listener(|this, _ev, _window, cx| this.cycle_field_type(cx)),
                            ))
                            .child(panels::hint("Click to change type.", theme)),
                    )
                    .child(panels::hint(
                        "Creates schema.json, a migration, default screens, and Rust models. Run `railui migrate` and restart the app.",
                        theme,
                    ))
                    .into_any_element();
                let actions = div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button(
                        "studio-dialog-cancel",
                        "Cancel",
                        ButtonKind::Ghost,
                        theme,
                        cx.listener(|this, _ev, _window, cx| this.close_dialog(cx)),
                    ))
                    .child(button(
                        "studio-dialog-create-resource",
                        "Create resource",
                        ButtonKind::Primary,
                        theme,
                        cx.listener(|this, _ev, window, cx| this.on_create_resource(window, cx)),
                    ))
                    .into_any_element();
                ("New resource", content, actions)
            }
            StudioDialog::AddField {
                resource,
                name,
                default_value,
                draft,
            } => {
                let kind = |enabled: bool| {
                    if enabled {
                        ButtonKind::Secondary
                    } else {
                        ButtonKind::Ghost
                    }
                };
                let mut flags = div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(button(
                        "studio-dialog-required",
                        flag_label("Required", draft.required),
                        kind(draft.required),
                        theme,
                        cx.listener(|this, _ev, _window, cx| {
                            this.toggle_field_flag(FieldFlag::Required, cx)
                        }),
                    ))
                    .child(button(
                        "studio-dialog-unique",
                        flag_label("Unique", draft.unique),
                        kind(draft.unique),
                        theme,
                        cx.listener(|this, _ev, _window, cx| {
                            this.toggle_field_flag(FieldFlag::Unique, cx)
                        }),
                    ))
                    .child(button(
                        "studio-dialog-in-list",
                        flag_label("In list", draft.in_list),
                        kind(draft.in_list),
                        theme,
                        cx.listener(|this, _ev, _window, cx| {
                            this.toggle_field_flag(FieldFlag::InList, cx)
                        }),
                    ));
                if draft.ty.is_text_like() {
                    flags = flags.child(button(
                        "studio-dialog-searchable",
                        flag_label("Searchable", draft.searchable),
                        kind(draft.searchable),
                        theme,
                        cx.listener(|this, _ev, _window, cx| {
                            this.toggle_field_flag(FieldFlag::Searchable, cx)
                        }),
                    ));
                }
                let content = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(panels::hint(format!("Resource: {resource}"), theme))
                    .child(input_block("Field name", &name, theme))
                    .child(input_block("Default (optional)", &default_value, theme))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(button(
                                "studio-dialog-field-type",
                                format!("Type: {}", draft.ty),
                                ButtonKind::Secondary,
                                theme,
                                cx.listener(|this, _ev, _window, cx| this.cycle_field_type(cx)),
                            ))
                            .child(panels::hint("Click to change type.", theme)),
                    )
                    .child(flags)
                    .child(panels::hint(
                        "New required fields need a default on existing tables; new unique fields cannot use a non-null default. Run `railui migrate` and restart the app.",
                        theme,
                    ))
                    .into_any_element();
                let actions = div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button(
                        "studio-dialog-cancel",
                        "Cancel",
                        ButtonKind::Ghost,
                        theme,
                        cx.listener(|this, _ev, _window, cx| this.close_dialog(cx)),
                    ))
                    .child(button(
                        "studio-dialog-add-field",
                        "Add field",
                        ButtonKind::Primary,
                        theme,
                        cx.listener(|this, _ev, window, cx| this.on_add_field(window, cx)),
                    ))
                    .into_any_element();
                ("Add field", content, actions)
            }
            StudioDialog::RenameTable {
                resource,
                current_table,
                input,
            } => {
                let content = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(panels::hint(
                        format!(
                            "Rename the {resource} table from {current_table} to a new name. Screen files and their ids move to the new table name, and a migration renames the SQLite table, indexes, triggers, and FTS objects."
                        ),
                        theme,
                    ))
                    .child(input_block("New table name", &input, theme))
                    .child(panels::hint(
                        "Existing rows move with the table. Run `railui migrate` and restart the app after the rename.",
                        theme,
                    ))
                    .into_any_element();
                let actions = div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button(
                        "studio-dialog-cancel",
                        "Cancel",
                        ButtonKind::Ghost,
                        theme,
                        cx.listener(|this, _ev, _window, cx| this.close_dialog(cx)),
                    ))
                    .child(button(
                        "studio-dialog-rename-table",
                        "Rename table",
                        ButtonKind::Primary,
                        theme,
                        cx.listener(|this, _ev, window, cx| this.on_rename_table(window, cx)),
                    ))
                    .into_any_element();
                ("Rename table", content, actions)
            }
        };

        let mut card = div()
            .w(px(480.0))
            .p_4()
            .rounded_md()
            .border_1()
            .border_color(rgb(theme.border))
            .bg(rgb(theme.panel))
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_lg().text_color(rgb(theme.text)).child(title));
        if let Some(message) = error {
            card = card.child(panels::diagnostic(message, theme));
        }
        card = card.child(content).child(actions);
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x000000b3))
                .child(card)
                .into_any_element(),
        )
    }
}

impl Render for StudioApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            if self.trace {
                let millis = self.started.elapsed().as_secs_f64() * 1000.0;
                eprintln!("railui: first render in {millis:.1} ms");
            }
        }

        let theme = self.theme;
        let top = self.render_top_bar(theme, cx);
        let left = self.render_left_panel(theme, cx);
        let center = self.render_canvas(theme, window, cx);
        let right = self.render_inspector(theme, cx);
        let bottom = self.render_status_bar(theme, cx);
        let dialog = self.render_dialog(theme, cx);

        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme.bg))
            .text_color(rgb(theme.text))
            .child(top)
            .child(
                div()
                    .w_full()
                    .flex_grow(1.0)
                    .flex()
                    .overflow_hidden()
                    .child(left)
                    .child(center)
                    .child(right),
            )
            .child(bottom);

        if let Some(dialog) = dialog {
            root = root.child(dialog);
        }

        if self.close_prompt {
            let screen_id = self.state.screen().id.clone();
            root = root.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x000000b3))
                    .child(
                        div()
                            .w(px(420.0))
                            .p_4()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(theme.border))
                            .bg(rgb(theme.panel))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .text_lg()
                                    .text_color(rgb(theme.text))
                                    .child("Unsaved changes"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(theme.muted))
                                    .child(format!("Save changes to {screen_id} before closing?")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(button(
                                        "studio-close-save",
                                        "Save & Close",
                                        ButtonKind::Primary,
                                        theme,
                                        cx.listener(|this, _ev, window, cx| {
                                            this.on_close_save(window, cx)
                                        }),
                                    ))
                                    .child(button(
                                        "studio-close-discard",
                                        "Discard & Close",
                                        ButtonKind::Danger,
                                        theme,
                                        cx.listener(|this, _ev, window, cx| {
                                            this.on_close_discard(window, cx)
                                        }),
                                    ))
                                    .child(button(
                                        "studio-close-cancel",
                                        "Cancel",
                                        ButtonKind::Secondary,
                                        theme,
                                        cx.listener(|this, _ev, _window, cx| {
                                            this.on_close_cancel(cx)
                                        }),
                                    )),
                            ),
                    ),
            );
        }

        root
    }
}
