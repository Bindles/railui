//! Studio canvas geometry and static page children.
//!
//! The page uses the same 24-column grid as the runtime. GPUI maps columns to
//! percentages so the page follows its measured width, while rows stay at a
//! fixed 32 px. Pointer events are wired by `app.rs`; this module only paints.

use railui_ui::Theme;
use railui_ui::gpui::{
    self, AnyElement, IntoElement, ParentElement, Styled, div, px, relative, rgb, rgba,
};
use railui_ui::preview::render_preview_node;

use crate::state::{CanvasMetrics, DragPreview, STUDIO_COLS, STUDIO_ROW_HEIGHT_PX, StudioState};

pub const LEFT_PANEL_WIDTH: f32 = 240.0;
pub const RIGHT_PANEL_WIDTH: f32 = 300.0;
pub const TOP_BAR_HEIGHT: f32 = 48.0;
pub const STATUS_BAR_HEIGHT: f32 = 28.0;

/// Page top-left in window pixels when the canvas scroll offset is zero.
pub const PAGE_ORIGIN_X: f32 = LEFT_PANEL_WIDTH + 16.0;
pub const PAGE_ORIGIN_Y: f32 = TOP_BAR_HEIGHT + 12.0;

pub const MIN_PAGE_WIDTH: f32 = 240.0;
pub const MAX_PAGE_WIDTH: f32 = 1100.0;

/// Fit the page into the center column with 16 px padding on each side.
pub fn page_width_for_viewport(viewport_width: f32) -> f32 {
    let center = viewport_width - LEFT_PANEL_WIDTH - RIGHT_PANEL_WIDTH;
    (center - 32.0).clamp(MIN_PAGE_WIDTH, MAX_PAGE_WIDTH)
}

/// Current pointer/metrics snapshot. Scroll offset is converted to a positive
/// downward scroll distance.
pub fn canvas_metrics(viewport_width: f32, scroll_offset_y: f32) -> CanvasMetrics {
    CanvasMetrics {
        origin_x: PAGE_ORIGIN_X,
        origin_y: PAGE_ORIGIN_Y,
        page_width: page_width_for_viewport(viewport_width),
        scroll_y: (-scroll_offset_y).max(0.0),
    }
}

fn grid_color(theme: Theme) -> gpui::Rgba {
    rgba((theme.border << 8) | 0x38)
}

fn column_fraction(column: f32) -> gpui::DefiniteLength {
    relative((column / STUDIO_COLS as f32).clamp(0.0, 1.0))
}

/// Vertical and horizontal 24-column grid lines.
pub fn render_grid(state: &StudioState, theme: Theme) -> Vec<AnyElement> {
    let mut lines = Vec::new();
    let color = grid_color(theme);
    for col in 1..STUDIO_COLS {
        lines.push(
            div()
                .absolute()
                .top(px(0.0))
                .left(relative(col as f32 / STUDIO_COLS as f32))
                .w(px(1.0))
                .h_full()
                .bg(color)
                .into_any_element(),
        );
    }
    let rows = state.page_rows();
    for row in 1..rows {
        lines.push(
            div()
                .absolute()
                .left(px(0.0))
                .top(px(row as f32 * STUDIO_ROW_HEIGHT_PX))
                .w_full()
                .h(px(1.0))
                .bg(color)
                .into_any_element(),
        );
    }
    lines
}

/// Preview nodes in document order (later nodes paint on top).
pub fn render_nodes(state: &StudioState, theme: Theme) -> Vec<AnyElement> {
    state
        .screen()
        .nodes
        .iter()
        .map(|node| {
            let rect = node.rect;
            div()
                .absolute()
                .left(column_fraction(rect.x as f32))
                .top(px(rect.y as f32 * STUDIO_ROW_HEIGHT_PX))
                .w(relative(rect.w as f32 / STUDIO_COLS as f32))
                .h(px(rect.h as f32 * STUDIO_ROW_HEIGHT_PX))
                .child(render_preview_node(node, theme))
                .into_any_element()
        })
        .collect()
}

/// Translucent drag target plus the selected-node outline and resize handles.
pub fn render_overlays(state: &StudioState, theme: Theme) -> Vec<AnyElement> {
    let mut overlays = Vec::new();
    if let Some(preview) = state.drag_preview() {
        overlays.push(drag_ghost(preview, theme));
    }
    let Some(selected_id) = state.selection() else {
        return overlays;
    };
    let Some(node) = state.screen().node(selected_id) else {
        return overlays;
    };
    let rect = state
        .drag_preview()
        .filter(|preview| preview.node_id.as_deref() == Some(selected_id))
        .map(|preview| preview.rect)
        .unwrap_or(node.rect);

    overlays.push(
        div()
            .absolute()
            .left(column_fraction(rect.x as f32))
            .top(px(rect.y as f32 * STUDIO_ROW_HEIGHT_PX))
            .w(relative(rect.w as f32 / STUDIO_COLS as f32))
            .h(px(rect.h as f32 * STUDIO_ROW_HEIGHT_PX))
            .border_2()
            .border_color(rgb(theme.accent))
            .rounded_md()
            .into_any_element(),
    );

    let right = (rect.x + rect.w) as f32;
    let middle = rect.x as f32 + rect.w as f32 / 2.0;
    let bottom = (rect.y + rect.h) as f32;
    let middle_y = rect.y as f32 + rect.h as f32 / 2.0;

    overlays.push(handle(right, middle_y * STUDIO_ROW_HEIGHT_PX, theme));
    overlays.push(handle(middle, bottom * STUDIO_ROW_HEIGHT_PX, theme));
    overlays.push(handle(right, bottom * STUDIO_ROW_HEIGHT_PX, theme));
    overlays
}

fn handle(column: f32, top_px: f32, theme: Theme) -> AnyElement {
    div()
        .absolute()
        .left(column_fraction(column))
        .top(px(top_px))
        .ml(px(-5.0))
        .mt(px(-5.0))
        .w(px(10.0))
        .h(px(10.0))
        .rounded_md()
        .bg(rgb(theme.accent))
        .border_1()
        .border_color(rgb(theme.panel))
        .into_any_element()
}

fn drag_ghost(preview: &DragPreview, theme: Theme) -> AnyElement {
    let rect = preview.rect;
    div()
        .absolute()
        .left(column_fraction(rect.x as f32))
        .top(px(rect.y as f32 * STUDIO_ROW_HEIGHT_PX))
        .w(relative(rect.w as f32 / STUDIO_COLS as f32))
        .h(px(rect.h as f32 * STUDIO_ROW_HEIGHT_PX))
        .rounded_md()
        .border_1()
        .border_color(rgb(theme.accent))
        .bg(rgba((theme.accent << 8) | 0x2e))
        .into_any_element()
}
