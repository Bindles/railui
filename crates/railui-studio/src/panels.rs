//! Small, GPUI-only presentation helpers shared by the Studio panels.

use railui_ui::Theme;
use railui_ui::gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div, px, rgb};

/// A small section heading used at the top of a panel group.
pub fn section_label(text: impl Into<SharedString>, theme: Theme) -> AnyElement {
    div()
        .w_full()
        .pt_2()
        .pb_1()
        .text_xs()
        .text_color(rgb(theme.accent))
        .child(text.into())
        .into_any_element()
}

/// A property label above an inspector input.
pub fn property_label(text: impl Into<SharedString>, theme: Theme) -> AnyElement {
    div()
        .w_full()
        .text_xs()
        .text_color(rgb(theme.muted))
        .child(text.into())
        .into_any_element()
}

/// A compact, non-interactive status pill.
pub fn pill(text: impl Into<SharedString>, color: u32, theme: Theme) -> AnyElement {
    div()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.border))
        .bg(rgb(theme.surface))
        .text_xs()
        .text_color(rgb(color))
        .child(text.into())
        .into_any_element()
}

/// A muted hint or empty-state line.
pub fn hint(text: impl Into<SharedString>, theme: Theme) -> AnyElement {
    div()
        .w_full()
        .text_xs()
        .text_color(rgb(theme.muted))
        .child(text.into())
        .into_any_element()
}

/// A red diagnostic line shown in the inspector.
pub fn diagnostic(text: impl Into<SharedString>, theme: Theme) -> AnyElement {
    div()
        .w_full()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.danger))
        .bg(rgb(theme.surface))
        .text_xs()
        .text_color(rgb(theme.danger))
        .child(text.into())
        .into_any_element()
}

/// A thin separator inside a panel.
pub fn separator(theme: Theme) -> AnyElement {
    div()
        .w_full()
        .h(px(1.0))
        .bg(rgb(theme.border))
        .into_any_element()
}
