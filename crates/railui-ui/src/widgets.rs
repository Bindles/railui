use gpui::prelude::*;
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, ElementId, Entity, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Window, div, rgb,
};

pub use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};

use crate::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

fn lift(color: u32, amount: i32) -> u32 {
    let r = ((color >> 16) & 0xff) as i32;
    let g = ((color >> 8) & 0xff) as i32;
    let b = (color & 0xff) as i32;
    let r = (r + amount).clamp(0, 255) as u32;
    let g = (g + amount).clamp(0, 255) as u32;
    let b = (b + amount).clamp(0, 255) as u32;
    (r << 16) | (g << 8) | b
}

/// A clickable text button. The id must be unique within the rendered tree.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    theme: Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label: SharedString = label.into();
    let (bg, hover_bg, border, fg) = match kind {
        ButtonKind::Primary => (
            theme.accent,
            lift(theme.accent, 24),
            theme.accent,
            theme.accent_text,
        ),
        ButtonKind::Secondary => (
            theme.surface,
            lift(theme.surface, 18),
            theme.border,
            theme.text,
        ),
        ButtonKind::Danger => (
            theme.danger,
            lift(theme.danger, 24),
            theme.danger,
            theme.accent_text,
        ),
        ButtonKind::Ghost => (theme.panel, theme.surface, theme.panel, theme.muted),
    };

    div()
        .id(id)
        .flex_none()
        .px_1()
        .py_1()
        .rounded_md()
        .border_1()
        .bg(rgb(bg))
        .border_color(rgb(border))
        .text_xs()
        .text_color(rgb(fg))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .child(label)
        .on_click(on_click)
        .into_any_element()
}

pub fn error_banner(message: impl Into<SharedString>, theme: Theme) -> AnyElement {
    let message: SharedString = message.into();
    div()
        .w_full()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.danger))
        .bg(rgb(theme.surface))
        .text_color(rgb(theme.danger))
        .child(message)
        .into_any_element()
}

pub fn notice_banner(message: impl Into<SharedString>, theme: Theme) -> AnyElement {
    let message: SharedString = message.into();
    div()
        .w_full()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.success))
        .bg(rgb(theme.surface))
        .text_color(rgb(theme.success))
        .child(message)
        .into_any_element()
}

pub fn new_input(
    window: &mut Window,
    cx: &mut App,
    value: &str,
    placeholder: &str,
) -> Entity<InputState> {
    let value = value.to_owned();
    let placeholder = placeholder.to_owned();
    cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(value)
            .placeholder(placeholder)
    })
}

pub fn new_textarea(
    window: &mut Window,
    cx: &mut App,
    value: &str,
    placeholder: &str,
) -> Entity<TextareaState> {
    let value = value.to_owned();
    let placeholder = placeholder.to_owned();
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .default_value(value)
            .placeholder(placeholder)
    })
}

pub fn input_element(state: &Entity<InputState>) -> AnyElement {
    Input::new(state).cleanable(true).into_any_element()
}

pub fn textarea_element(state: &Entity<TextareaState>) -> AnyElement {
    Textarea::new(state).into_any_element()
}

pub fn input_value(state: &Entity<InputState>, cx: &App) -> String {
    state.read(cx).value().to_string()
}

pub fn textarea_value(state: &Entity<TextareaState>, cx: &App) -> String {
    state.read(cx).value().to_string()
}

pub fn set_input_value(
    state: &Entity<InputState>,
    value: impl Into<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let value = value.into();
    state.update(cx, |state, cx| state.set_value(value, window, cx));
}

pub fn set_textarea_value(
    state: &Entity<TextareaState>,
    value: impl Into<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let value = value.into();
    state.update(cx, |state, cx| state.set_value(value, window, cx));
}

pub fn on_input_change<T: 'static>(
    cx: &mut Context<T>,
    state: &Entity<InputState>,
    mut f: impl FnMut(&mut T, &mut Context<T>) + 'static,
) -> Subscription {
    cx.subscribe(state, move |this, _state, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            f(this, cx);
        }
    })
}

pub fn on_textarea_change<T: 'static>(
    cx: &mut Context<T>,
    state: &Entity<TextareaState>,
    mut f: impl FnMut(&mut T, &mut Context<T>) + 'static,
) -> Subscription {
    cx.subscribe(state, move |this, _state, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            f(this, cx);
        }
    })
}
