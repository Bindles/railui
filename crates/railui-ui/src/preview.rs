use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px, rgb};
use railui_core::schema::humanize;
use railui_core::{Node, NodeBody};

use crate::theme::Theme;

/// Render a non-interactive look-alike for one screen node. The caller places
/// the returned element inside a fixed-size parent. No pointers or actions are
/// attached.
pub fn render_preview_node(node: &Node, theme: Theme) -> AnyElement {
    match &node.body {
        NodeBody::Heading { text } => div()
            .size_full()
            .flex()
            .items_center()
            .text_xl()
            .text_color(rgb(theme.text))
            .child(text.clone())
            .into_any_element(),
        NodeBody::Text { text } => div()
            .size_full()
            .flex()
            .items_center()
            .text_sm()
            .text_color(rgb(theme.muted))
            .child(text.clone())
            .into_any_element(),
        NodeBody::Field { field, label } => {
            let label = label
                .clone()
                .filter(|l| !l.trim().is_empty())
                .unwrap_or_else(|| humanize(field));
            div()
                .size_full()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_sm().text_color(rgb(theme.muted)).child(label))
                .child(
                    div()
                        .w_full()
                        .flex_grow(1.0)
                        .min_h(px(28.0))
                        .px_3()
                        .flex()
                        .items_center()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(theme.border))
                        .bg(rgb(theme.surface))
                        .text_sm()
                        .text_color(rgb(theme.muted))
                        .child("…"),
                )
                .into_any_element()
        }
        NodeBody::Button { label, action } => {
            let (bg, fg) = if action == "delete_record" {
                (theme.danger, theme.accent_text)
            } else {
                (theme.accent, theme.accent_text)
            };
            div()
                .size_full()
                .rounded_md()
                .bg(rgb(bg))
                .text_color(rgb(fg))
                .flex()
                .items_center()
                .justify_center()
                .px_2()
                .child(label.clone())
                .into_any_element()
        }
        NodeBody::Search { placeholder } => {
            let placeholder = placeholder
                .clone()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or_else(|| "Search".to_string());
            div()
                .size_full()
                .px_3()
                .flex()
                .items_center()
                .rounded_md()
                .border_1()
                .border_color(rgb(theme.border))
                .bg(rgb(theme.surface))
                .text_sm()
                .text_color(rgb(theme.muted))
                .child(placeholder)
                .into_any_element()
        }
        NodeBody::Table { columns } => {
            let columns: Vec<String> = match columns {
                Some(cols) if !cols.is_empty() => cols.iter().map(|c| humanize(c)).collect(),
                _ => vec![
                    "Column 1".to_string(),
                    "Column 2".to_string(),
                    "Column 3".to_string(),
                ],
            };
            let mut header = div()
                .w_full()
                .px_3()
                .py_2()
                .flex()
                .gap_2()
                .rounded_md()
                .bg(rgb(theme.surface))
                .border_1()
                .border_color(rgb(theme.border))
                .text_sm()
                .text_color(rgb(theme.muted));
            for column in &columns {
                header = header.child(div().flex_grow(1.0).child(column.clone()));
            }
            let mut root = div().size_full().flex().flex_col().gap_1().child(header);
            for _row in 0..3 {
                let mut row = div().w_full().px_3().py_2().flex().gap_2().items_center();
                for _column in &columns {
                    row = row.child(
                        div()
                            .flex_grow(1.0)
                            .h(px(8.0))
                            .rounded_md()
                            .bg(rgb(theme.border)),
                    );
                }
                root = root.child(row);
            }
            root.into_any_element()
        }
        NodeBody::Divider => div()
            .size_full()
            .flex()
            .items_center()
            .child(div().w_full().h(px(1.0)).bg(rgb(theme.border)))
            .into_any_element(),
    }
}
