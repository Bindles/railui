use crate::screen::{NodeKind, Rect};

pub const COLS: i32 = 24;
pub const MAX_ROWS: i32 = 120;
pub const ROW_HEIGHT_PX: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

pub fn min_size(kind: NodeKind) -> Size {
    let (w, h) = match kind {
        NodeKind::Heading => (4, 1),
        NodeKind::Text => (3, 1),
        NodeKind::Field => (4, 2),
        NodeKind::Button => (3, 2),
        NodeKind::Search => (4, 2),
        NodeKind::Table => (8, 4),
        NodeKind::Divider => (2, 1),
    };
    Size { w, h }
}

/// Clamp a rect to the minimum size for its kind and to the column bounds.
/// Rows are unbounded; use `clamp_rect_to` when the page row cap applies.
pub fn clamp_rect(rect: Rect, kind: NodeKind, cols: i32) -> Rect {
    clamp_rect_to(rect, kind, cols, i32::MAX / 2)
}

/// Clamp a rect to minimum size, columns, and maximum rows.
pub fn clamp_rect_to(rect: Rect, kind: NodeKind, cols: i32, max_rows: i32) -> Rect {
    let min = min_size(kind);
    let cols = cols.max(min.w);
    let max_rows = max_rows.max(min.h);
    let w = rect.w.max(min.w).min(cols);
    let h = rect.h.max(min.h).min(max_rows);
    let x = rect.x.clamp(0, cols - w);
    let y = rect.y.clamp(0, max_rows - h);
    Rect { x, y, w, h }
}
